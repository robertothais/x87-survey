// Text shown on the console while the survey runs. Everything here is plain
// ASCII and fits in 80 columns, and the progress line is redrawn with a
// carriage return only, so it works on a DOS console without ANSI.SYS.
use crate::cases::OPS;
use crate::cpu::Cpu;
use crate::report::Report;
use crate::result::Mismatch;
use crate::survey;
use alloc::{format, string::String};
use core::fmt::Write;
use core::time::Duration;

pub const RESULT_FILE: &str = "results.jsn";

fn grouped(n: u64) -> String {
    let digits = format!("{n}");
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i != 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn clock(d: Duration) -> String {
    let s = d.as_secs();
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

fn span(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min {} s", s / 60, s % 60),
        _ => format!("{} h {} min", s / 3600, s / 60 % 60),
    }
}

fn plural(n: u64, word: &str) -> String {
    format!("{} {word}{}", grouped(n), if n == 1 { "" } else { "s" })
}

// Brand strings come from the CPU; keep the console output plain ASCII.
fn ascii(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c == ' ' || c.is_ascii_graphic() {
                c
            } else {
                '?'
            }
        })
        .collect()
}

fn mnemonic(k: usize) -> String {
    OPS[k].name().to_ascii_uppercase()
}

fn kind(m: Mismatch) -> &'static str {
    match m {
        Mismatch::ValueOnly => "result value",
        Mismatch::StatusOnly => "status flags",
        Mismatch::Both => "value and status flags",
    }
}

fn tested(report: &Report, k: usize) -> u64 {
    report.counts[k].compared.iter().flatten().sum()
}

fn translated(cpu: &Cpu) -> bool {
    cpu.virtualization == Some("translated")
}

pub fn header(cpu: &Cpu) -> String {
    let mut out = format!("x87-survey {}\n", env!("CARGO_PKG_VERSION"));
    let cpu_name = ascii(&cpu.describe());
    if translated(cpu) {
        // The translator's CPUID describes an imaginary processor.
        write!(
            out,
            "CPU: none. This x86 code is being translated, not run on an x86 processor.\n\
             The translator reports: {cpu_name}\n\
             Results from translated runs can't be used for the survey.\n"
        )
        .unwrap();
    } else {
        writeln!(out, "CPU: {cpu_name}").unwrap();
    }
    out.push_str("Testing for up to 12 hours. Press Ctrl-C to stop early and save results.\n\n");
    out
}

pub struct Console {
    corpus: usize,
    shared_reported: bool,
    announced: [bool; 8],
    second: Option<u64>,
    drawn: usize,
}

impl Console {
    pub fn new(corpus: usize) -> Self {
        Self {
            corpus,
            shared_reported: false,
            announced: [false; 8],
            second: None,
            drawn: 0,
        }
    }

    // Prints a permanent line over the progress line.
    fn line(&mut self, out: &mut String, text: &str) {
        out.push('\r');
        out.push_str(text);
        for _ in text.len()..self.drawn {
            out.push(' ');
        }
        out.push('\n');
        self.drawn = 0;
    }

    // Returns the text to print, at most once per second of elapsed time.
    pub fn update(&mut self, report: &Report, elapsed: Duration) -> String {
        let second = elapsed.as_secs();
        let mut out = String::new();
        if self.second == Some(second) {
            return out;
        }
        self.second = Some(second);
        if !self.shared_reported && report.shared.len() == self.corpus {
            self.shared_reported = true;
            let matched = report.shared.iter().filter(|s| s.mismatch.is_none());
            let text = format!(
                "Reference cases: {} of {} match the model.",
                matched.count(),
                self.corpus
            );
            self.line(&mut out, &text);
        }
        for k in 0..OPS.len() {
            if self.announced[k] {
                continue;
            }
            let Some(first) = report.first_mismatch[k] else {
                continue;
            };
            self.announced[k] = true;
            let text = format!(
                "  {}  {}: first difference ({})",
                clock(elapsed),
                mnemonic(k),
                kind(first)
            );
            self.line(&mut out, &text);
        }
        let tested: u64 = (0..OPS.len()).map(|k| tested(report, k)).sum();
        let differences = report.counts.iter().map(|c| c.total_mismatched()).sum();
        let mut status = format!(
            "  {}  {} tested  {}",
            clock(elapsed),
            grouped(tested),
            plural(differences, "difference")
        );
        if second > 0 {
            let rate = u128::from(tested) * 1000 / elapsed.as_millis();
            write!(status, "  {}/s", grouped(rate as u64)).unwrap();
        }
        out.push('\r');
        out.push_str(&status);
        for _ in status.len()..self.drawn {
            out.push(' ');
        }
        self.drawn = status.len();
        out
    }

    pub fn summary(&mut self, report: &Report, elapsed: Duration) -> String {
        let mut out = String::new();
        if self.drawn != 0 {
            out.push('\n');
            self.drawn = 0;
        }
        let ending = if survey::running(false, elapsed) {
            "Stopped"
        } else {
            "Finished"
        };
        writeln!(out, "\n{ending} after {}.\n", span(elapsed)).unwrap();
        if !has_measurements(report) {
            out.push_str(
                "No measurements were taken. Run the test again and let it go a little\n\
                 longer.\n",
            );
            return out;
        }

        let rows = (0..OPS.len()).map(|k| (mnemonic(k), tested(report, k), &report.counts[k]));
        let total: u64 = (0..OPS.len()).map(|k| tested(report, k)).sum();
        let differences: u64 = report.counts.iter().map(|c| c.total_mismatched()).sum();
        let row = |out: &mut String, name: &str, n: u64, d: u64| {
            write!(out, "{name:<11}{:>14}{:>14}", grouped(n), grouped(d)).unwrap();
            if differences != 0 {
                write!(out, "{:>10}", percent(d, n)).unwrap();
            }
            out.push('\n');
        };
        write!(
            out,
            "{:<11}{:>14}{:>14}",
            "Instruction", "Tested", "Differences"
        )
        .unwrap();
        out.push_str(if differences != 0 {
            "   Percent\n"
        } else {
            "\n"
        });
        for (name, n, counts) in rows {
            row(&mut out, &name, n, counts.total_mismatched());
        }
        row(&mut out, "All", total, differences);

        let checked = report.shared.len();
        let matched = report
            .shared
            .iter()
            .filter(|s| s.mismatch.is_none())
            .count();
        write!(
            out,
            "\nReference cases: {matched} of {checked} match the model"
        )
        .unwrap();
        if checked < self.corpus {
            write!(out, " (stopped before all {} were run)", self.corpus).unwrap();
        }
        out.push_str(".\n\n");
        if differences == 0 && matched == checked {
            out.push_str(
                "Your FPU matched the model exactly on every input tested. A clean result\n\
                 is useful too: it confirms the model for this CPU.\n",
            );
        } else {
            out.push_str(
                "Your FPU gave different results from the model for some inputs. These\n\
                 differences are exactly what the survey is looking for.\n",
            );
        }
        out
    }
}

fn has_measurements(report: &Report) -> bool {
    !report.shared.is_empty() || (0..OPS.len()).any(|k| tested(report, k) != 0)
}

// One decimal place, without floating point.
fn percent(part: u64, whole: u64) -> String {
    if part == 0 || whole == 0 {
        return "0%".into();
    }
    let tenths = (u128::from(part) * 1000 + u128::from(whole) / 2) / u128::from(whole);
    if tenths == 0 {
        return "<0.1%".into();
    }
    format!("{}.{}%", tenths / 10, tenths % 10)
}

pub fn saved(cpu: &Cpu, report: &Report, ok: bool) -> String {
    if !ok {
        format!("\nCould not write {RESULT_FILE}.\n")
    } else if translated(cpu) {
        format!(
            "\nSaved {RESULT_FILE}. Translated runs can't be used, so please don't upload it.\n"
        )
    } else if !has_measurements(report) {
        format!("\nSaved {RESULT_FILE}, but it has no measurements to upload.\n")
    } else {
        format!("\nSaved {RESULT_FILE}. Please upload it at https://x87survey.org. Thank you!\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cases::generate;
    use crate::report::SharedResult;
    use crate::result::predict;

    #[test]
    fn header_names_the_cpu_unless_the_code_is_translated() {
        let mut cpu = Cpu {
            vendor: "GenuineIntel".into(),
            family: 6,
            model: 44,
            brand: Some("VirtualApple @ 2.50GHz".into()),
            ..Cpu::default()
        };
        let native = header(&cpu);
        assert!(native.contains("\nCPU: VirtualApple @ 2.50GHz, family 6 model 44 stepping 0\n"));
        assert!(!native.contains("translated"));
        cpu.virtualization = Some("translated");
        let text = header(&cpu);
        assert!(text.contains("\nCPU: none. This x86 code is being translated"));
        assert!(text.contains(
            "\nThe translator reports: VirtualApple @ 2.50GHz, family 6 model 44 stepping 0\n"
        ));
        assert!(
            text.lines()
                .all(|l| l.len() < 80 || l.starts_with("The translator"))
        );
    }

    #[test]
    fn formats_counts_and_durations() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(17_474_432), "17,474,432");
        assert_eq!(clock(Duration::from_secs(297)), "0:04:57");
        assert_eq!(clock(Duration::from_secs(12 * 3600)), "12:00:00");
        assert_eq!(span(Duration::from_millis(296_759)), "4 min 56 s");
        assert_eq!(span(Duration::from_secs(7500)), "2 h 5 min");
        assert_eq!(plural(1, "difference"), "1 difference");
        assert_eq!(percent(1_057_181, 5_450_676), "19.4%");
        assert_eq!(percent(1, 5_450_676), "<0.1%");
        assert_eq!(ascii("Intel\u{ae} N100\n"), "Intel? N100?");
    }

    fn report(tested: u64, mismatched: u64) -> Report {
        let mut report = Report::default();
        for counts in &mut report.counts {
            counts.compared[0][0] = tested;
            counts.mismatched[0][0] = mismatched;
            counts.value_only = mismatched;
        }
        report
    }

    #[test]
    fn redraws_progress_once_per_second_and_announces_events_on_their_own_lines() {
        let mut console = Console::new(1);
        let mut r = report(0, 0);
        assert_eq!(
            console.update(&r, Duration::ZERO),
            "\r  0:00:00  0 tested  0 differences"
        );
        assert_eq!(console.update(&r, Duration::from_millis(999)), "");

        let case = generate(1, 0);
        let (expected, mask) = predict(case);
        r.shared.push(SharedResult {
            id: 1,
            actual: expected,
            mask,
            mismatch: None,
        });
        r = Report {
            counts: report(1_000_000, 0).counts,
            ..r
        };
        r.counts[0].status_only = 1;
        r.first_mismatch[0] = Some(Mismatch::StatusOnly);
        let text = console.update(&r, Duration::from_millis(2500));
        let lines: Vec<&str> = text.split('\n').collect();
        assert_eq!(
            lines,
            [
                "\rReference cases: 1 of 1 match the model.",
                "\r  0:00:02  FSIN: first difference (status flags)",
                "\r  0:00:02  8,000,000 tested  1 difference  3,200,000/s",
            ]
        );
        for line in &lines {
            assert!(line.len() < 80);
        }
        // Each event is announced once.
        let text = console.update(&r, Duration::from_secs(3));
        assert!(!text.contains("first difference") && !text.contains("Reference"));
    }

    #[test]
    fn summary_reports_a_clean_run() {
        let mut console = Console::new(384);
        let text = console.summary(&report(2_184_304, 0), Duration::from_millis(296_759));
        assert!(text.starts_with("\nStopped after 4 min 56 s.\n\n"));
        assert!(text.contains("Instruction        Tested   Differences\n"));
        assert!(text.contains("FSIN            2,184,304             0\n"));
        assert!(text.contains("All            17,474,432             0\n"));
        assert!(text.contains("of 0 match the model (stopped before all 384 were run)."));
        assert!(text.contains("matched the model exactly"));
        assert!(text.lines().all(|l| l.len() < 80));
    }

    #[test]
    fn summary_reports_differences_with_percentages() {
        let mut console = Console::new(0);
        let text = console.summary(
            &report(5_450_676, 1_057_181),
            Duration::from_secs(12 * 3600),
        );
        assert!(text.starts_with("\nFinished after 12 h 0 min.\n\n"));
        assert!(text.contains("Instruction        Tested   Differences   Percent\n"));
        assert!(text.contains("FSIN            5,450,676     1,057,181     19.4%\n"));
        assert!(text.contains("exactly what the survey is looking for"));
        assert!(text.lines().all(|l| l.len() < 80));
    }

    #[test]
    fn summary_and_save_message_without_measurements() {
        let mut console = Console::new(384);
        let empty = Report::default();
        assert!(
            console
                .summary(&empty, Duration::ZERO)
                .contains("No measurements")
        );
        let cpu = Cpu::default();
        assert!(saved(&cpu, &empty, true).contains("no measurements to upload"));
        assert!(saved(&cpu, &report(1, 0), true).contains("https://x87survey.org"));
        assert!(saved(&cpu, &report(1, 0), false).contains("Could not write"));
        let rosetta = Cpu {
            virtualization: Some("translated"),
            ..Cpu::default()
        };
        assert!(saved(&rosetta, &report(1, 0), true).contains("don't upload"));
    }
}
