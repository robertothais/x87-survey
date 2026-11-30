use crate::cases::{Case, Op};
use softfpu::{
    Extended,
    x86::{self, transcendental as t},
};

pub const C1: u16 = 1 << 9;
pub const C2: u16 = 1 << 10;
pub const TOP: u16 = 7 << 11;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Observation {
    pub first: Extended,
    pub second: Option<Extended>,
    pub status: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mismatch {
    ValueOnly,
    StatusOnly,
    Both,
}

impl Mismatch {
    pub fn name(self) -> &'static str {
        match self {
            Self::ValueOnly => "value_only",
            Self::StatusOnly => "status_only",
            Self::Both => "both",
        }
    }
}

impl Observation {
    pub fn mismatch(self, other: Self, mask: u16) -> Option<Mismatch> {
        let value = self.first != other.first || self.second != other.second;
        let status = (self.status ^ other.status) & mask != 0;
        match (value, status) {
            (false, false) => None,
            (true, false) => Some(Mismatch::ValueOnly),
            (false, true) => Some(Mismatch::StatusOnly),
            (true, true) => Some(Mismatch::Both),
        }
    }
}

// Both operands start on the stack, y in ST(1) and x in ST(0).
pub fn predict(c: Case) -> (Observation, u16) {
    let rc = x86::rounding_from_bits(c.rc);
    let settle = |r: x86::Computed<Extended>| r.settle(|u| t::round(u, rc));
    let mut second = None;
    let mut extra = 0;
    let mut top = 6;
    let mut mask = TOP | 0x3f | C1;
    let result = match c.op {
        Op::Fsin | Op::Fcos | Op::Fsincos | Op::Fptan => {
            mask |= C2;
            let first = match c.op {
                Op::Fsin => t::sin(c.x),
                Op::Fcos => t::cos(c.x),
                Op::Fsincos => t::sin_cos(c.x).map(|(sine, cosine)| {
                    let sine = settle(sine);
                    top = 5;
                    second = Some(sine.value);
                    extra = sine.exceptions.0;
                    cosine
                }),
                Op::Fptan => t::tan(c.x),
                _ => unreachable!(),
            };
            let Some(value) = first else {
                return (
                    Observation {
                        first: c.x,
                        second: None,
                        status: (6 << 11) | C2,
                    },
                    mask & !C1,
                );
            };
            settle(value)
        }
        Op::F2xm1 => settle(t::exp2m1(c.x)),
        Op::Fpatan | Op::Fyl2x | Op::Fyl2xp1 => {
            top = 7;
            let value = match c.op {
                Op::Fpatan => t::atan2(c.y, c.x),
                Op::Fyl2x => t::y_log2(c.x, c.y),
                Op::Fyl2xp1 => t::y_log2p1(c.x, c.y),
                _ => unreachable!(),
            };
            settle(value)
        }
    };
    let first = if c.op == Op::Fptan {
        top = 5;
        second = Some(result.value);
        Extended::from_i64(1)
    } else {
        result.value
    };
    let mut status = (top << 11) | u16::from(result.exceptions.0 | extra);
    if result.rounded_up {
        status |= C1;
    }
    (
        Observation {
            first,
            second,
            status,
        },
        mask,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cases::generate;

    #[test]
    fn zero_cosine_and_tiny_cosine_have_equal_values_and_different_flags() {
        let mut c = generate(9, 1);
        c.x = Extended::zero(false);
        let (zero, mask) = predict(c);
        c.x = Extended {
            sign_exponent: 16383 - 69,
            significand: 1 << 63,
        };
        let (tiny, _) = predict(c);
        assert_eq!(zero.first, tiny.first);
        assert_eq!(zero.status & 0x3f, 0);
        assert_eq!(tiny.status & 0x3f, 32);
        assert_eq!(zero.mismatch(tiny, mask), Some(Mismatch::StatusOnly));
    }

    #[test]
    fn compares_both_full_width_results_and_only_scored_flags() {
        let c = Case {
            x: Extended::zero(false),
            ..generate(3, 2)
        };
        let (expected, mask) = predict(c);
        assert_eq!(expected.first, Extended::from_i64(1));
        assert_eq!(expected.second, Some(c.x));
        let mut actual = expected;
        actual.first.significand ^= 1;
        assert_eq!(actual.mismatch(expected, mask), Some(Mismatch::ValueOnly));
        actual = expected;
        actual.second = Some(Extended::zero(true));
        assert_eq!(actual.mismatch(expected, mask), Some(Mismatch::ValueOnly));
        actual = expected;
        actual.status ^= 1 << 8;
        assert_eq!(actual.mismatch(expected, mask), None);
        actual.status ^= 1;
        assert_eq!(actual.mismatch(expected, mask), Some(Mismatch::StatusOnly));
        actual.second = None;
        assert_eq!(actual.mismatch(expected, mask), Some(Mismatch::Both));
    }

    #[test]
    fn rejected_tangent_preserves_top_and_operand() {
        let c = Case {
            x: Extended {
                sign_exponent: 16383 + 63,
                significand: 1 << 63,
            },
            ..generate(7, 3)
        };
        let (r, _) = predict(c);
        assert_eq!(
            r,
            Observation {
                first: c.x,
                second: None,
                status: (6 << 11) | C2
            }
        );
    }
}
