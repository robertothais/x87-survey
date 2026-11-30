use softfpu::Extended;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Fsin,
    Fcos,
    Fsincos,
    Fptan,
    Fpatan,
    F2xm1,
    Fyl2x,
    Fyl2xp1,
}

impl Op {
    pub fn name(self) -> &'static str {
        match self {
            Self::Fsin => "Fsin",
            Self::Fcos => "Fcos",
            Self::Fsincos => "Fsincos",
            Self::Fptan => "Fptan",
            Self::Fpatan => "Fpatan",
            Self::F2xm1 => "F2xm1",
            Self::Fyl2x => "Fyl2x",
            Self::Fyl2xp1 => "Fyl2xp1",
        }
    }
}

pub const OPS: [Op; 8] = [
    Op::Fsin,
    Op::Fcos,
    Op::Fsincos,
    Op::Fptan,
    Op::Fpatan,
    Op::F2xm1,
    Op::Fyl2x,
    Op::Fyl2xp1,
];

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct Case {
    pub op: Op,
    pub rc: u8,
    pub class: usize,
    pub x: Extended,
    pub y: Extended,
}

pub const CLASS_COUNT: usize = 8;
pub fn classes(op: Op) -> [&'static str; CLASS_COUNT] {
    match op {
        Op::Fsin | Op::Fcos | Op::Fsincos | Op::Fptan => [
            "tiny",
            "direct",
            "table",
            "table_edge",
            "transition",
            "pi_multiple",
            "large",
            "range_limit",
        ],
        Op::Fpatan => [
            "tiny_ratio",
            "direct_ratio",
            "table_ratio",
            "table_edge",
            "table_center",
            "equal_magnitude",
            "tiny_transition",
            "wide",
        ],
        Op::F2xm1 => [
            "tiny",
            "direct",
            "lower_table",
            "upper_table",
            "table_edge",
            "table_center",
            "transition",
            "endpoint",
        ],
        Op::Fyl2x => [
            "direct",
            "table",
            "table_edge",
            "table_center",
            "transition",
            "near_one",
            "power_of_two",
            "wide",
        ],
        Op::Fyl2xp1 => [
            "tiny",
            "direct",
            "positive_table",
            "negative_table",
            "table_edge",
            "table_center",
            "transition",
            "wide",
        ],
    }
}

const BIAS: i32 = 16383;
const INTEGER: u64 = 1 << 63;

fn normal(exponent: i32, significand: u64) -> Extended {
    Extended {
        sign_exponent: (BIAS + exponent) as u16,
        significand,
    }
}

// Exact positive integer times a power of two. All callers supply normal values.
fn dyadic(n: u64, scale: i32) -> Extended {
    let shift = n.leading_zeros();
    normal(scale + 63 - shift as i32, n << shift)
}

// Offset a positive normal by a few representable values across binade boundaries.
fn neighbor(v: Extended, offset: i32) -> Extended {
    let index = (u128::from(v.sign_exponent) << 63) | u128::from(v.significand & !INTEGER);
    let shifted = index.wrapping_add_signed(i128::from(offset));
    Extended {
        sign_exponent: (shifted >> 63) as u16,
        significand: INTEGER | (shifted as u64 & !INTEGER),
    }
}

pub(crate) struct Random(pub(crate) u64);
impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    pub(crate) fn below(&mut self, bound: u64) -> u64 {
        // Multiply-and-reject maps a 64-bit draw evenly into 0..bound.
        loop {
            let product = u128::from(self.next()) * u128::from(bound);
            let low = product as u64;
            if low >= bound || low >= bound.wrapping_neg() % bound {
                return (product >> 64) as u64;
            }
        }
    }

    fn between(&mut self, low: i32, high: i32) -> i32 {
        low + (self.next() % (high - low + 1) as u64) as i32
    }

    fn signed(&mut self, mut v: Extended) -> Extended {
        v.sign_exponent |= ((self.next() & 1) as u16) << 15;
        v
    }

    fn magnitude(&mut self, low: i32, high: i32) -> Extended {
        let exponent = self.between(low, high);
        let bits = self.next();
        let fraction = match self.next() % 8 {
            0 => 1 << (bits % 63),
            1 => u64::MAX << (bits % 63),
            _ => bits,
        };
        normal(exponent, INTEGER | fraction)
    }

    fn near(&mut self, v: Extended) -> Extended {
        neighbor(v, self.between(-4, 4))
    }

    fn tiny(&mut self) -> Extended {
        if self.next() & 31 == 0 {
            Extended::zero(false)
        } else {
            self.magnitude(-16382, -69)
        }
    }

    fn multiplier(&mut self) -> Extended {
        let magnitude = match self.next() % 4 {
            0 => self.magnitude(-16382, 16383),
            1 => self.magnitude(-16382, -16368),
            2 => self.magnitude(16368, 16383),
            _ => self.magnitude(-20, 20),
        };
        self.signed(magnitude)
    }
}

// Round k times the stored x87 pi/2 to extended precision before choosing
// neighbors. The 67-bit constant and at most 59-bit k fit in one u128.
fn half_pi_multiple(k: u64) -> Extended {
    let product = u128::from(k) * 0x6_487ed511_0b4611a6_u128;
    let shift = 64 - product.leading_zeros();
    let high = product >> shift;
    let halfway = 1u128 << (shift - 1);
    let low = product & ((1u128 << shift) - 1);
    let rounded = high + u128::from(low > halfway || (low == halfway && high & 1 != 0));
    let exponent = 63 + shift as i32 - 66;
    if rounded > u128::from(u64::MAX) {
        normal(exponent + 1, INTEGER)
    } else {
        normal(exponent, rounded as u64)
    }
}

fn trig(r: &mut Random, class: usize) -> Extended {
    let magnitude = match class {
        0 => r.tiny(),
        1 => r.magnitude(-68, -3),
        2 => {
            let mut v = r.magnitude(-2, -1);
            // Keep the unreduced argument below 3/4, inside the table path.
            if v.exponent() == BIAS - 1 {
                v.significand &= !(1 << 62);
            }
            v
        }
        3 => {
            let edges = [4, 5, 6, 7, 8, 10, 12];
            let edge = edges[(r.next() % 7) as usize];
            r.near(dyadic(edge, -4))
        }
        4 => {
            let exp = [-68, -32, -2][(r.next() % 3) as usize];
            r.near(normal(exp, INTEGER))
        }
        5 => {
            let bits = r.between(1, 59);
            let k = 1 + r.next() % ((1u64 << bits) - 1);
            r.near(half_pi_multiple(k))
        }
        6 => r.magnitude(0, 62),
        7 => r.near(normal(63, INTEGER)),
        _ => unreachable!(),
    };
    r.signed(magnitude)
}

fn exp2m1(r: &mut Random, class: usize) -> Extended {
    let magnitude = match class {
        0 => r.tiny(),
        1 => r.magnitude(-68, -3),
        2 => r.magnitude(-2, -2),
        3 => r.magnitude(-1, -1),
        4 | 5 => {
            // Sixteen cells per binade. Edges and midpoints are exact dyadics.
            let exponent = r.between(-2, -1);
            let cell = r.between(16, 31) as u64;
            r.near(dyadic(2 * cell + u64::from(class == 5), exponent - 5))
        }
        6 => {
            let exponent = if r.next() & 1 == 0 { -68 } else { -2 };
            r.near(normal(exponent, INTEGER))
        }
        7 => neighbor(normal(0, INTEGER), -r.between(0, 4)),
        _ => unreachable!(),
    };
    r.signed(magnitude)
}

fn atan(r: &mut Random, class: usize) -> (Extended, Extended) {
    let scale = r.between(-1000, 1000);
    let d = normal(scale, INTEGER);
    let (n, d) = match class {
        0 => (r.magnitude(scale - 512, scale - 41), d),
        1 => (r.magnitude(scale - 40, scale - 6), d),
        2 => (r.magnitude(scale - 4, scale - 1), d),
        3 | 4 => {
            let k = if class == 3 {
                2 * r.between(1, 31) + 1
            } else {
                2 * r.between(2, 32)
            };
            // The common odd factor varies both significands and preserves exact ties.
            let factor = (r.next() >> 12) | 1;
            let n = dyadic(factor * k as u64, scale - 6);
            (r.near(n), dyadic(factor, scale))
        }
        5 => {
            let d = r.magnitude(-1000, 1000);
            (r.near(d), d)
        }
        6 => (r.near(normal(scale - 40, INTEGER)), d),
        7 => (r.magnitude(-16382, 16383), r.magnitude(-16382, 16383)),
        _ => unreachable!(),
    };
    let pair = (r.signed(n), r.signed(d));
    if r.next() & 1 == 0 {
        pair
    } else {
        (pair.1, pair.0)
    }
}

fn log2(r: &mut Random, class: usize) -> Extended {
    match class {
        0 => {
            // Pick an interior encoding on either side of one.
            if r.next() & 1 == 0 {
                normal(-1, u64::MAX - (r.next() >> 3))
            } else {
                normal(0, INTEGER + 1 + (r.next() % ((1 << 60) - 1)))
            }
        }
        1 => r.magnitude(1, 128),
        2 | 3 => {
            let cell = r.between(32, 63) as u64;
            let exponent = r.between(2, 512);
            r.near(dyadic(2 * cell + u64::from(class == 3), exponent - 6))
        }
        4 => {
            let edge = if r.next() & 1 == 0 { 7 } else { 9 };
            r.near(dyadic(edge, -3))
        }
        5 => r.near(normal(0, INTEGER)),
        6 => {
            let exponent = r.between(-16380, 16380);
            r.near(normal(exponent, INTEGER))
        }
        7 => r.magnitude(-16382, 16383),
        _ => unreachable!(),
    }
}

fn log2p1(r: &mut Random, class: usize) -> Extended {
    match class {
        0 | 1 | 7 => {
            let v = match class {
                0 => r.tiny(),
                1 => r.magnitude(-68, -4),
                _ => r.magnitude(-16382, -3),
            };
            r.signed(v)
        }
        2 => r.magnitude(-3, -3),
        3 => {
            let mut v = r.magnitude(-3, -3);
            v.sign_exponent |= 0x8000;
            v
        }
        4 | 5 => {
            // For negative x, 1+x is in the preceding binade. Its table
            // spacing is 1/64, versus 1/32 for positive x.
            let negative = r.next() & 1 == 0;
            let (k, shift) = if negative {
                (r.between(8, 17), -7)
            } else {
                (r.between(4, 12), -6)
            };
            let mut x = r.near(dyadic((2 * k + i32::from(class == 5)) as u64, shift));
            if negative {
                x.sign_exponent |= 0x8000;
            }
            x
        }
        6 => {
            let x = r.near(normal(-3, INTEGER));
            r.signed(x)
        }
        _ => unreachable!(),
    }
}

pub fn generate(seed: u64, index: u64) -> Case {
    let op = OPS[(index % 8) as usize];
    let rc = ((index / 8) % 4) as u8;
    let class = ((index / 32 + index % 8 + u64::from(rc)) % CLASS_COUNT as u64) as usize;
    let mut rng = Random(seed ^ Random(index).next());
    let (x, y) = match op {
        Op::Fpatan => atan(&mut rng, class),
        Op::Fyl2x => (log2(&mut rng, class), rng.multiplier()),
        Op::Fyl2xp1 => (log2p1(&mut rng, class), rng.multiplier()),
        Op::F2xm1 => (exp2m1(&mut rng, class), Extended::zero(false)),
        _ => (trig(&mut rng, class), Extended::zero(false)),
    };
    Case {
        op,
        rc,
        class,
        x,
        y,
    }
}

#[cfg(test)]
mod tests;
impl Case {
    pub fn control_word(self) -> u16 {
        0x037f | (u16::from(self.rc) << 10)
    }
}

// Add one round of neighbors after each full sweep of the generated classes.
pub fn search_case(seed: u64, index: u64, corpus: &[crate::shared::Entry]) -> Case {
    let sweep = OPS.len() as u64 * 4 * CLASS_COUNT as u64;
    let cycle = sweep + 32;
    let offset = index % cycle;
    if offset < sweep {
        return generate(seed, index / cycle * sweep + offset);
    }
    let mut rng = Random(seed ^ Random(index).next());
    let op = (offset % 8) as usize;
    let row = (rng.next() % (corpus.len() / 8) as u64) as usize;
    let mut case = corpus[row * 8 + op].case;
    case.rc = ((offset - sweep) / 8) as u8;
    case.class = CLASS_COUNT;
    let perturb_y = matches!(case.op, Op::Fpatan | Op::Fyl2x | Op::Fyl2xp1) && rng.next() & 1 != 0;
    let v = if perturb_y { &mut case.y } else { &mut case.x };
    let sign = v.sign_exponent & 0x8000;
    let mut positive = *v;
    positive.sign_exponent &= 0x7fff;
    // Stay within the normal-or-zero domain handled by the survey adapter.
    if positive.is_zero() {
        positive = normal(-16382, INTEGER);
    }
    let distance = rng.between(1, 8);
    let mut step = if rng.next() & 1 == 0 {
        distance
    } else {
        -distance
    };
    let upper = if !perturb_y && case.op == Op::F2xm1 {
        normal(0, INTEGER)
    } else if !perturb_y && case.op == Op::Fyl2xp1 {
        normal(-2, INTEGER)
    } else {
        normal(16383, u64::MAX)
    };
    let candidate = neighbor(positive, step);
    if candidate.exponent() == 0
        || (candidate.exponent(), candidate.significand) > (upper.exponent(), upper.significand)
    {
        step = -step;
    }
    *v = neighbor(positive, step);
    v.sign_exponent |= sign;
    case
}
