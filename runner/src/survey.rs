use crate::cases::{self, Case};
use crate::report::{Difference, EXAMPLE_LIMIT, Report, SharedResult};
use crate::result::{Mismatch, Observation, predict};
use crate::shared;
use core::time::Duration;

const LIMIT: Duration = Duration::from_secs(12 * 60 * 60);

pub fn running(interrupted: bool, elapsed: Duration) -> bool {
    !interrupted && elapsed < LIMIT
}

pub fn collect(
    seed: u64,
    corpus: &[shared::Entry],
    mut keep_running: impl FnMut(&Report) -> bool,
    mut execute: impl FnMut(Case) -> Observation,
) -> Report {
    let mut report = Report::default();
    for entry in corpus {
        if !keep_running(&report) {
            return report;
        }
        let actual = execute(entry.case);
        let (expected, mask) = predict(entry.case);
        report.shared.push(SharedResult {
            id: entry.id,
            actual,
            mask,
            mismatch: actual.mismatch(expected, mask),
        });
    }
    let mut sampler = cases::Random(seed ^ 0x87dc_a8ef_39e6_42b5);
    for index in 0.. {
        if !keep_running(&report) {
            break;
        }
        let case = cases::search_case(seed, index, corpus);
        let actual = execute(case);
        let (expected, mask) = predict(case);
        let op = case.op as usize;
        let rc = usize::from(case.rc);
        let counts = &mut report.counts[op];
        counts.compared[rc][case.class] += 1;
        let Some(kind) = actual.mismatch(expected, mask) else {
            continue;
        };
        counts.mismatched[rc][case.class] += 1;
        report.first_mismatch[op].get_or_insert(kind);
        match kind {
            Mismatch::ValueOnly => counts.value_only += 1,
            Mismatch::StatusOnly => counts.status_only += 1,
            Mismatch::Both => counts.both += 1,
        }
        let examples = &mut report.differences[op];
        let example = || Difference {
            index,
            case,
            expected,
            actual,
            mask,
        };
        if examples.len() < EXAMPLE_LIMIT {
            examples.push(example());
        } else {
            // Reservoir sampling gives every mismatch for this instruction the same chance.
            let slot = sampler.below(counts.total_mismatched());
            if slot < EXAMPLE_LIMIT as u64 {
                examples[slot as usize] = example();
            }
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(limit: usize, seed: u64, execute: impl Fn(Case) -> Observation) -> Report {
        let mut remaining = 0..limit;
        collect(
            seed,
            &shared::corpus(),
            |_| remaining.next().is_some(),
            execute,
        )
    }

    #[test]
    fn stops_at_deadline_or_on_interrupt() {
        assert!(running(false, LIMIT - Duration::from_nanos(1)));
        assert!(!running(false, LIMIT));
        assert!(!running(false, LIMIT + Duration::from_secs(1)));
        assert!(!running(true, Duration::ZERO));
    }

    #[test]
    fn partial_shared_results_and_seed_independent_fingerprint() {
        let partial = sample(17, 10, |c| predict(c).0);
        let full = sample(384 + 288, 20, |c| predict(c).0);
        assert_eq!(partial.shared.len(), 17);
        assert_eq!(full.shared.len(), 384);
        for (a, b) in partial.shared.iter().zip(&full.shared) {
            assert_eq!((a.id, a.actual), (b.id, b.actual));
        }
        for counts in full.counts {
            assert!(counts.compared.iter().flatten().all(|&n| n == 1));
        }
    }

    #[test]
    fn sample_limit_keeps_counting_and_preserves_generated_inputs() {
        let corpus = shared::corpus();
        let mut calls = 0..(384 + 512);
        let mut i = 0usize;
        let results = collect(
            37,
            &corpus,
            |_| calls.next().is_some(),
            |c| {
                let mut actual = predict(c).0;
                // All shared cases differ, then rotate through all three kinds per opcode.
                let group = i.saturating_sub(384) / 8 % 3;
                if group != 1 {
                    actual.first.significand ^= 1;
                }
                if group != 0 {
                    actual.status ^= 1;
                }
                i += 1;
                actual
            },
        );
        assert!(results.shared.iter().all(|r| r.mismatch.is_some()));
        for op in cases::OPS {
            let k = op as usize;
            assert_eq!(
                results.counts[k].mismatched.iter().flatten().sum::<u64>(),
                64
            );
            assert_eq!(results.differences[k].len(), EXAMPLE_LIMIT);
            let counts = &results.counts[k];
            assert_eq!(
                (counts.value_only, counts.status_only, counts.both),
                (22, 21, 21)
            );
            // The first eight generated cases change only the value.
            assert_eq!(results.first_mismatch[k], Some(Mismatch::ValueOnly));
            assert!(results.differences[k].iter().any(|d| d.index >= 32 * 8));
            for example in &results.differences[k] {
                assert_eq!(example.case, cases::search_case(37, example.index, &corpus));
            }
        }
    }
}
