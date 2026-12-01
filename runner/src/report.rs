use crate::cases::{CLASS_COUNT, Case, OPS, Op, classes};
use crate::cpu::Cpu;
use crate::result::{Mismatch, Observation};
use crate::shared;
use alloc::{format, string::String, vec::Vec};
use core::fmt::{self, Write};
use core::time::Duration;
use softfpu::Extended;

pub const SEARCH_CLASSES: usize = CLASS_COUNT + 1;
pub const EXAMPLE_LIMIT: usize = 32;

pub struct SharedResult {
    pub id: u32,
    pub actual: Observation,
    pub mask: u16,
    pub mismatch: Option<Mismatch>,
}

#[derive(Default)]
pub struct Counts {
    pub compared: [[u64; SEARCH_CLASSES]; 4],
    pub mismatched: [[u64; SEARCH_CLASSES]; 4],
    pub value_only: u64,
    pub status_only: u64,
    pub both: u64,
}

impl Counts {
    pub fn total_mismatched(&self) -> u64 {
        self.value_only + self.status_only + self.both
    }
}

pub struct Difference {
    pub index: u64,
    pub case: Case,
    pub expected: Observation,
    pub actual: Observation,
    pub mask: u16,
}

#[derive(Default)]
pub struct Report {
    pub shared: Vec<SharedResult>,
    pub counts: [Counts; 8],
    pub differences: [Vec<Difference>; 8],
    // The kind of each instruction's first generated mismatch, for the console.
    pub first_mismatch: [Option<Mismatch>; 8],
}

fn hex(v: Extended) -> String {
    format!("{:04x}{:016x}", v.sign_exponent, v.significand)
}

fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0}'..='\u{1f}' => write!(&mut out, "\\u{:04x}", u32::from(c)).unwrap(),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

fn optional(s: Option<&str>) -> String {
    s.map_or_else(|| "null".into(), json_string)
}

fn observation(out: &mut impl Write, r: Observation) -> fmt::Result {
    write!(
        out,
        r#"{{"st0":"{}","st1":{},"status":"{:04x}"}}"#,
        hex(r.first),
        optional(r.second.map(hex).as_deref()),
        r.status
    )
}

// Writes CPUID registers as hex strings, or null when the CPU didn't report them.
fn registers(out: &mut impl Write, registers: Option<[u32; 4]>) -> fmt::Result {
    match registers {
        Some([a, b, c, d]) => write!(out, r#"["{a:08x}","{b:08x}","{c:08x}","{d:08x}"]"#),
        None => write!(out, "null"),
    }
}

fn cpu_json(out: &mut impl Write, c: &Cpu) -> fmt::Result {
    write!(
        out,
        r#"{{"vendor":{},"family":{},"model":{},"stepping":{},"brand":{},"microcode":{},"virtualization":{},"processor_info":"#,
        json_string(&c.vendor),
        c.family,
        c.model,
        c.stepping,
        optional(c.brand.as_deref()),
        optional(c.microcode.as_deref()),
        json_string(c.virtualization.unwrap_or("unknown"))
    )?;
    registers(out, c.processor_info)?;
    write!(out, r#","cache_descriptors":"#)?;
    registers(out, c.cache_descriptors)?;
    write!(out, "}}")
}

fn counts_json(out: &mut impl Write, op: Op, counts: &Counts) -> fmt::Result {
    let mut class_names = classes(op).to_vec();
    class_names.push("shared_neighbor");
    write!(
        out,
        r#""{}":{{"comparisons":{},"mismatches":{},"mismatch_kinds":{{"value_only":{},"status_only":{},"both":{}}},"classes":{:?},"comparisons_by_rounding_and_class":{:?},"mismatches_by_rounding_and_class":{:?}}}"#,
        op.name(),
        counts.compared.iter().flatten().sum::<u64>(),
        counts.total_mismatched(),
        counts.value_only,
        counts.status_only,
        counts.both,
        class_names,
        counts.compared,
        counts.mismatched
    )
}

fn difference(out: &mut impl Write, d: &Difference) -> fmt::Result {
    write!(out, r#"{{"index":{}"#, d.index)?;
    write!(
        out,
        r#","op":"{}","x":"{}","y":"{}","control_word":"{:04x}","status_mask":"{:04x}","expected":"#,
        d.case.op.name(),
        hex(d.case.x),
        hex(d.case.y),
        d.case.control_word(),
        d.mask
    )?;
    observation(out, d.expected)?;
    write!(out, r#","actual":"#)?;
    observation(out, d.actual)?;
    write!(out, "}}")
}

impl Report {
    pub fn json(&self, build: &str, cpu: &Cpu, seed: u64, elapsed: Duration) -> String {
        let mut out = String::new();
        self.write(&mut out, build, cpu, seed, elapsed)
            .expect("formatting into a String");
        out
    }

    fn write(
        &self,
        out: &mut impl Write,
        build: &str,
        cpu: &Cpu,
        seed: u64,
        elapsed: Duration,
    ) -> fmt::Result {
        write!(
            out,
            r#"{{"run":{{"runner":"{}","build":{},"shared_corpus":{},"softfpu":"0.2.3","softfpu_commit":"bec381a37a7f298243cea330d8f0547569ddfeca","seed":"{seed:016x}","elapsed_ms":{},"cpu":"#,
            env!("CARGO_PKG_VERSION"),
            json_string(build),
            shared::VERSION,
            elapsed.as_millis()
        )?;
        cpu_json(out, cpu)?;
        writeln!(out, "}},\"shared\":{{")?;
        for (i, r) in self.shared.iter().enumerate() {
            if i != 0 {
                writeln!(out, ",")?;
            }
            write!(out, r#""{}":{{"matches":{},"#, r.id, r.mismatch.is_none())?;
            if let Some(kind) = r.mismatch {
                write!(out, r#""mismatch_kind":"{}","#, kind.name())?;
            }
            write!(out, r#""status_mask":"{:04x}","actual":"#, r.mask)?;
            observation(out, r.actual)?;
            write!(out, "}}")?;
        }
        writeln!(out, "}},\"counts\":{{")?;
        for op in OPS {
            if op as usize != 0 {
                writeln!(out, ",")?;
            }
            counts_json(out, op, &self.counts[op as usize])?;
        }
        writeln!(out, "}},\"mismatches\":[")?;
        for (i, d) in self.differences.iter().flatten().enumerate() {
            if i != 0 {
                writeln!(out, ",")?;
            }
            difference(out, d)?;
        }
        writeln!(out, "]}}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quotes_cpu_strings_and_preserves_full_width() {
        assert_eq!(json_string("A\"\\\n"), r#""A\"\\\u000a""#);
        assert_eq!(
            hex(Extended {
                sign_exponent: 0x3fff,
                significand: (1 << 63) + 1
            }),
            "3fff8000000000000001"
        );
    }

    #[test]
    fn writes_cpuid_registers_as_hex_or_null() {
        let mut cpu = Cpu {
            processor_info: Some([0x0686, 2, 0, 0x0383_fbff]),
            cache_descriptors: Some([0x0302_0101, 0, 0, 0x0c04_0882]),
            ..Cpu::default()
        };
        let mut out = String::new();
        cpu_json(&mut out, &cpu).unwrap();
        assert!(out.ends_with(concat!(
            r#""processor_info":["00000686","00000002","00000000","0383fbff"],"#,
            r#""cache_descriptors":["03020101","00000000","00000000","0c040882"]}"#
        )));
        cpu.processor_info = None;
        cpu.cache_descriptors = None;
        out.clear();
        cpu_json(&mut out, &cpu).unwrap();
        assert!(out.ends_with(r#""processor_info":null,"cache_descriptors":null}"#));
    }
}
