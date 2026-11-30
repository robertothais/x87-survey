use super::*;

// Adjacent normal magnitudes have adjacent keys, including at binade boundaries.
fn key(v: Extended) -> u128 {
    (u128::from(v.sign_exponent & 0x7fff) << 63) | u128::from(v.significand & !INTEGER)
}

fn cases(op: Op) -> impl Iterator<Item = Case> {
    (0..32_768).map(move |i| generate(0xd6b18423, 8 * i + op as u64))
}

#[test]
fn schedule_covers_every_instruction_mode_and_class() {
    let mut counts = [[[0; CLASS_COUNT]; 4]; 8];
    for i in 0..256 {
        let c = generate(42, i);
        counts[c.op as usize][c.rc as usize][c.class] += 1;
    }
    assert_eq!(counts, [[[1; CLASS_COUNT]; 4]; 8]);
}

#[test]
fn seed_and_index_reproduce_the_exact_operands() {
    assert_eq!(Random(0).next(), 0xe220a8397b1dcdaf);
    for index in [0, 9, 402, 13_934_856_000] {
        assert_eq!(generate(1, index), generate(1, index));
    }
    assert!((0..32).any(|i| generate(1, i) != generate(2, i)));
}

#[test]
fn exponential_samples_tiny_direct_and_table_interiors_and_every_table_boundary() {
    let quarter = key(dyadic(1, -2));
    let half = key(dyadic(1, -1));
    let one = key(dyadic(1, 0));
    let edges: Vec<_> = (16..32)
        .map(|k| key(dyadic(k, -6)))
        .chain((16..32).map(|k| key(dyadic(k, -5))))
        .collect();
    let mut sides = [[false; 3]; 32];
    let mut bins = [0; 4];
    for c in cases(Op::F2xm1) {
        let x = key(c.x);
        assert!(x <= one);
        if !c.x.is_zero() && x < key(dyadic(1, -68)) {
            bins[0] += 1;
        }
        if (key(dyadic(1, -68)) + 5..quarter - 4).contains(&x) {
            bins[1] += 1;
        }
        if (quarter + 5..half - 4).contains(&x) {
            bins[2] += 1;
        }
        if (half + 5..one - 4).contains(&x) {
            bins[3] += 1;
        }
        for (i, &edge) in edges.iter().enumerate() {
            if x.abs_diff(edge) <= 4 {
                sides[i][side(x, edge)] = true;
            }
        }
    }
    assert!(bins.iter().all(|&n| n >= 3000), "{bins:?}");
    assert_eq!(sides, [[true; 3]; 32]);
}

fn side(x: u128, edge: u128) -> usize {
    match x.cmp(&edge) {
        std::cmp::Ordering::Less => 0,
        std::cmp::Ordering::Equal => 1,
        std::cmp::Ordering::Greater => 2,
    }
}

#[test]
fn arctangent_straddles_every_table_tie_with_real_operand_pairs() {
    let mut sides = [[false; 3]; 31];
    let mut quadrants = [[0; 2]; 4];
    for c in cases(Op::Fpatan) {
        let swapped = key(c.x) > key(c.y);
        quadrants[usize::from(c.x.negative()) * 2 + usize::from(c.y.negative())]
            [usize::from(swapped)] += 1;
        let (n, d) = if swapped { (c.y, c.x) } else { (c.x, c.y) };
        let shift = d.exponent() - n.exponent();
        if shift > 6 {
            continue;
        }
        let denominator = u128::from(d.significand) << shift;
        let numerator = u128::from(n.significand) * 64;
        let k = (numerator + denominator / 2) / denominator;
        if (3..=63).contains(&k) && k % 2 == 1 {
            let tie = k * denominator;
            if numerator.abs_diff(tie) <= 4 * 64 {
                sides[((k - 3) / 2) as usize][side(numerator, tie)] = true;
            }
        }
    }
    assert_eq!(sides, [[true; 3]; 31]);
    assert!(quadrants.into_iter().flatten().all(|n| n > 1000));
}

#[test]
fn trigonometric_inputs_exercise_both_polynomials_reduction_and_range_limit() {
    for op in [Op::Fsin, Op::Fcos, Op::Fsincos, Op::Fptan] {
        let mut bins = [0; 5];
        let mut limits = [false; 3];
        let mut quadrants = [false; 4];
        for c in cases(op) {
            let x = key(c.x);
            let e = c.x.exponent() - BIAS;
            if !c.x.is_zero() && e < -68 {
                bins[0] += 1;
            }
            if (-68..-2).contains(&e) {
                bins[1] += 1;
            }
            if (key(dyadic(1, -2))..key(dyadic(3, -2))).contains(&x) {
                bins[2] += 1;
            }
            if (1..63).contains(&e) {
                bins[3] += 1;
            }
            if e >= 63 {
                bins[4] += 1;
            }
            let edge = key(dyadic(1, 63));
            if x.abs_diff(edge) <= 4 {
                limits[side(x, edge)] = true;
            }
            if (2..10).contains(&e) {
                let angle = (c.x.significand as f64) * 2f64.powi(e - 63);
                let k = angle / std::f64::consts::FRAC_PI_2;
                if (k - k.round()).abs() < 2.0 * f64::EPSILON * k {
                    quadrants[k.round() as usize % 4] = true;
                }
            }
        }
        assert!(bins.iter().all(|&n| n >= 1000), "{op:?} {bins:?}");
        assert_eq!(limits, [true; 3]);
        assert_eq!(quadrants, [true; 4]);
    }
}

#[test]
fn logarithms_sample_both_paths_and_neighbors_of_the_transition_and_table_edges() {
    for op in [Op::Fyl2x, Op::Fyl2xp1] {
        let mut direct = 0;
        let mut table = 0;
        let mut sides = [[false; 3]; 2];
        let mut edges = [[false; 3]; 2];
        let mut extremes = [0; 2];
        for c in cases(op) {
            let x = key(c.x);
            let inside = if op == Op::Fyl2x {
                assert!(!c.x.negative());
                (key(dyadic(7, -3)) + 1..key(dyadic(9, -3))).contains(&x)
            } else {
                let bound = if c.x.negative() {
                    dyadic(9, -5)
                } else {
                    dyadic(13, -5)
                };
                assert!(x <= key(bound));
                x < key(dyadic(1, -3))
            };
            if inside {
                direct += 1;
            } else {
                table += 1;
            }
            let e = c.y.exponent() - BIAS;
            if e < -16367 {
                extremes[0] += 1;
            }
            if e >= 16368 {
                extremes[1] += 1;
            }
            if op == Op::Fyl2x {
                for (i, k) in [7, 9].into_iter().enumerate() {
                    let t = key(dyadic(k, -3));
                    if x.abs_diff(t) <= 4 {
                        sides[i][side(x, t)] = true;
                    }
                }
                // Normalize the significand and inspect two interior table boundaries.
                let m = key(normal(0, c.x.significand));
                for (i, k) in [35, 61].into_iter().enumerate() {
                    let t = key(dyadic(k, -5));
                    if m.abs_diff(t) <= 4 {
                        edges[i][side(m, t)] = true;
                    }
                }
            } else {
                let i = usize::from(c.x.negative());
                let t = key(dyadic(1, -3));
                if x.abs_diff(t) <= 4 {
                    sides[i][side(x, t)] = true;
                }
                let edge = if c.x.negative() {
                    key(dyadic(11, -6))
                } else {
                    key(dyadic(7, -5))
                };
                if x.abs_diff(edge) <= 4 {
                    edges[i][side(x, edge)] = true;
                }
            }
        }
        assert!(direct >= 3000 && table >= 3000);
        assert_eq!(sides, [[true; 3]; 2]);
        assert_eq!(edges, [[true; 3]; 2]);
        assert!(extremes.into_iter().all(|n| n > 1000));
    }
}
