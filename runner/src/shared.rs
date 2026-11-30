use crate::cases::{Case, OPS};
use alloc::vec::Vec;
use softfpu::Extended;

pub const VERSION: u32 = 1;

pub struct Entry {
    pub id: u32,
    pub case: Case,
}

// Each consecutive set contains one case per opcode in OPS order.
pub fn corpus() -> Vec<Entry> {
    include_str!("../data/shared.txt")
        .lines()
        .enumerate()
        .map(|(i, line)| {
            let mut fields = line.split_ascii_whitespace();
            let id = fields.next().unwrap().parse().unwrap();
            let op = OPS[i % OPS.len()];
            assert_eq!(fields.next().unwrap(), op.name());
            let rc = fields.next().unwrap().parse().unwrap();
            let operand = |s: &str| Extended {
                sign_exponent: u16::from_str_radix(&s[..4], 16).unwrap(),
                significand: u64::from_str_radix(&s[4..], 16).unwrap(),
            };
            let x = operand(fields.next().unwrap());
            let y = operand(fields.next().unwrap());
            Entry {
                id,
                case: Case {
                    op,
                    rc,
                    x,
                    y,
                    class: 0,
                },
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    #[test]
    fn fixed_ids_and_all_modes_for_each_instruction() {
        let mut ids = BTreeSet::new();
        let mut counts = [[0; 4]; 8];
        for entry in corpus() {
            assert!(ids.insert(entry.id));
            counts[entry.case.op as usize][entry.case.rc as usize] += 1;
        }
        assert_eq!(counts, [[12; 4]; 8]);
    }
}
