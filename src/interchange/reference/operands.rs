//! Operands that select every path of the kernels.

use std::{vec, vec::Vec};

use super::{MODES, Model, Number, Rounding, U256};

/// The operands of one check.
#[derive(Clone, Copy, Debug)]
pub(in super::super) struct Case<const N: usize> {
    pub(in super::super) args: [Number; N],
    /// Subtract instead of adding.
    pub(in super::super) minus: bool,
    pub(in super::super) mode: Rounding,
}

/// A fixed sequence of 256-bit words.
pub(super) fn random() -> impl Iterator<Item = U256> {
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    core::iter::repeat_with(move || {
        U256::from_limbs(core::array::from_fn(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed.wrapping_mul(0x2545_f491_4f6c_dd1d)
        }))
    })
}

impl<const B: usize, const L: usize> Model<B, L> {
    /// Coefficients at ties, carries and the ends of the precision.
    fn coefficients(&self) -> Vec<U256> {
        let one = U256::from(1);
        let (top, nines) = (U256::from(self.ten(self.p - 1)), self.nines());
        let five = top * U256::from(5);
        vec![
            U256::ZERO,
            one,
            U256::from(5),
            U256::from(25),
            top,
            five,
            five + one,
            // 499...9, 999...8 and 333...5.
            five - one,
            nines - one,
            nines / U256::from(3) + U256::from(2),
            nines,
        ]
    }

    /// Pairs of finite numbers at every distance that selects another path,
    /// also next to both exponent limits.
    pub(in super::super) fn pairs(&self) -> impl Iterator<Item = Case<2>> {
        let p = self.p;
        let near = [
            -p - 3,
            -p - 2,
            -p - 1,
            -p,
            -20,
            -19,
            -2,
            -1,
            0,
            1,
            2,
            p + 1,
            p + 2,
        ];
        let bases = [0, self.emin(), self.etiny(), self.etop(), -self.emax / 2];
        let exps: Vec<i64> = bases
            .iter()
            .flat_map(|base| near.iter().map(move |d| base + d))
            .filter(|e| (self.etiny()..=self.etop()).contains(e))
            .collect();
        let (coeffs, n, k) = (self.coefficients(), exps.len(), self.coefficients().len());
        (0..k * k).flat_map(move |i| {
            let (x, y) = (coeffs[i / k], coeffs[i % k]);
            let exps = exps.clone();
            (0..n * n)
                // Without optimization, take a sample.
                .filter(move |j| !cfg!(debug_assertions) || (i * 5 + j) % 11 == 0)
                .map(move |j| Case {
                    args: [
                        Number::finite((i + j) % 2 == 1, x, exps[j / n]),
                        Number::finite(false, y, exps[j % n]),
                    ],
                    minus: j % 3 == 0,
                    mode: MODES[(i + j / 2) % 8],
                })
        })
    }

    /// Products beside a third and a fourth operand at every distance that
    /// selects another path, with cancellation and the exponent limits.
    pub(in super::super) fn products_of_four(&self) -> impl Iterator<Item = Case<4>> {
        let p = self.p;
        let gaps = [
            -2 * p - 2,
            -2 * p,
            -p - 2,
            -p,
            -p + 1,
            -1,
            0,
            1,
            p - 1,
            p + 1,
            p + 2,
            p + 3,
            2 * p - 1,
            2 * p,
            2 * p + 1,
            2 * p + 2,
            3 * p + 2,
        ];
        // The first and the last base are not exponents of the format.
        let bases = [
            self.etiny() - p,
            self.etiny(),
            self.emin(),
            0,
            self.emax - 3 * p,
            self.etop(),
            self.emax + 1,
        ];
        let (coeffs, range) = (self.coefficients(), self.etiny()..=self.etop());
        let (k, n) = (coeffs.len(), gaps.len() * bases.len());
        (0..k * k * k * n)
            // Without optimization, take a sample.
            .filter(|i| !cfg!(debug_assertions) || i % 13 == 0)
            .filter_map(move |i| {
                let (rest, gap, base) = (i / n, gaps[i % n / 7], bases[i % 7]);
                if !range.contains(&(base + gap)) {
                    return None;
                }
                let [x, y, z] = [rest / k / k, rest / k % k, rest % k].map(|j| coeffs[j]);
                let i = i + 1;
                Some(Case {
                    args: [
                        Number::finite(i & 1 != 0, x, base / 2),
                        Number::finite(false, y, base - base / 2),
                        Number::finite(i & 2 != 0, z, base + gap),
                        Number::finite(false, coeffs[i % k], 0),
                    ],
                    minus: i % 3 == 0,
                    mode: MODES[(i / 4) % 8],
                })
            })
    }

    /// Numbers with random digits and lengths, four at a time. The exponents
    /// of four are within 3 P of each other.
    pub(super) fn scattered(&self) -> impl Iterator<Item = [Number; 4]> {
        let (low, span) = (self.etiny(), (self.etop() - self.etiny()) as u64);
        let mut words = random();
        core::iter::from_fn(move || {
            let base = (words.next()?.as_limbs()[0] % span) as i64;
            let mut four = [Number::finite(false, U256::ZERO, 0); 4];
            for x in &mut four {
                let [a, b, c, _] = words.next()?.into_limbs();
                let len = (a % self.p as u64) as i64 + 1;
                let coeff = words.next()? % U256::from(self.ten(len));
                let gap = (b % (3 * self.p) as u64) as i64;
                let exp = low + (base + gap).min(span as i64);
                *x = Number::finite(c % 2 == 0, coeff, exp);
            }
            Some(four)
        })
    }

    /// Four operands at a time, of which one in eight is a special value or a
    /// zero. The product or the quotient of the first two, the third and the
    /// product of the last two are next to one of the exponent limits.
    pub(super) fn edges(&self) -> impl Iterator<Item = [Number; 4]> {
        let (p, low, top) = (self.p, self.etiny(), self.etop());
        let special: Vec<_> = self
            .boundaries()
            .into_iter()
            .filter(|x| !matches!(x, Number::Finite { coeff, .. } if !coeff.is_zero()))
            .collect();
        let mut words = random();
        core::iter::from_fn(move || {
            let [a, b, c, d] = words.next()?.into_limbs();
            let limit = if a % 2 == 0 { low } else { top };
            let first = low + (b % (top - low + 1) as u64) as i64;
            let second = if a & 2 == 0 {
                limit - first
            } else {
                first - limit
            };
            // Move each exponent by at most 2 P + 1.
            let near = |e: i64, x: u64| e + (x % (4 * p + 3) as u64) as i64 - 2 * p - 1;
            let exps = [first, near(second, c), near(limit, d), near(0, c >> 32)];
            let mut four = [Number::finite(false, U256::ZERO, 0); 4];
            for (x, exp) in four.iter_mut().zip(exps) {
                let [a, b, c, _] = words.next()?.into_limbs();
                if a % 8 == 0 {
                    *x = special[b as usize % special.len()];
                    continue;
                }
                let one = U256::from(1);
                let ten = U256::from(self.ten((b % self.p as u64) as i64));
                let coeff = match c % 8 {
                    0 => ten,
                    1 => ten * U256::from(5),
                    2 => ten * U256::from(10) - one,
                    _ => words.next()? % (ten * U256::from(10)),
                };
                *x = Number::finite(a & 8 != 0, coeff, exp.clamp(low, top));
            }
            Some(four)
        })
    }

    /// Special values, signed zeros and numbers at both exponent limits.
    pub(super) fn boundaries(&self) -> Vec<Number> {
        let nan = |neg, signaling, payload| Number::Nan {
            neg,
            signaling,
            payload,
        };
        let small = |n: u64| U256::from(n);
        let top = U256::from(self.ten(self.p - 1));
        let (one, nines, longest) = (small(1), self.nines(), top - small(1));
        let (low, high, p) = (self.etiny(), self.etop(), self.p);
        let mut all = vec![
            nan(false, false, U256::ZERO),
            nan(true, false, small(17)),
            nan(false, false, longest),
            nan(false, true, U256::ZERO),
            nan(true, true, small(1234)),
            nan(true, true, longest),
        ];
        for neg in [false, true] {
            all.push(Number::Infinite { neg });
            for (coeff, exp) in [
                (U256::ZERO, 0),
                (U256::ZERO, low),
                (U256::ZERO, high),
                (one, 0),
                (one, low),
                // The largest subnormal and the least normal number.
                (longest, low),
                (top, low),
                (nines, high),
            ] {
                all.push(Number::finite(neg, coeff, exp));
            }
        }
        for (i, (coeff, exp)) in [
            (small(3), 0),
            (small(5), -1),
            (nines, 0),
            (small(10), low),
            (small(5), low + 1),
            (nines, low),
            (one, self.emin()),
            (one, high),
            (top, high),
            (small(5), high - 1),
            (small(99), high + 2 - p),
            // The quotient by one has P + 1 digits, then P.
            (one, p),
            (top, 0),
            (one, -p),
            // Pairs of these reach either limit.
            (nines, low / 2),
            (small(20), low / 2 - 3),
            (nines, self.emax / 2),
            (small(7), self.emax / 2 + 1),
            (small(4), 1),
        ]
        .into_iter()
        .enumerate()
        {
            all.push(Number::finite(i % 4 == 3, coeff, exp));
        }
        all
    }

    /// Words that a canonical encoder never writes, with the numbers that
    /// they stand for.
    pub(super) fn redundant(&self, dpd: bool) -> Vec<(U256, Number)> {
        let one = U256::from(1);
        let (t, w) = (self.trailing(), self.continuation());
        let zero = |neg, exp| Number::finite(neg, U256::ZERO, exp);
        let nan = |payload| Number::Nan {
            neg: false,
            signaling: false,
            payload,
        };
        // Every bit that an infinity ignores.
        let infinite = ((one << (t + w)) - one) | U256::from(30) << (t + w);
        let mut all = vec![(infinite, Number::Infinite { neg: false })];
        // Ignored bits between the kind of a NaN and its payload.
        let quiet = U256::from(31) << (t + w);
        all.push((quiet | one << t | one, nan(one)));
        if dpd {
            // The last declet holds 999 in any of four ways.
            let exp = one << (t + w + 3);
            let three = U256::from(999);
            let biased = 1i64 << w;
            for bits in [0xff, 0x1ff, 0x2ff, 0x3ff] {
                let x = Number::finite(false, three, biased + self.etiny());
                all.push((exp | U256::from(bits), x));
                all.push((quiet | U256::from(bits), nan(three)));
            }
            return all;
        }
        // One more than the largest coefficient, in the form that holds it.
        let above = self.nines() + one;
        if above >> (t + 3) == U256::ZERO {
            all.push((above, zero(false, self.etiny())));
        } else {
            let low = above & ((one << (t + 1)) - one);
            all.push((
                U256::from(3) << (t + w + 3) | low,
                zero(false, self.etiny()),
            ));
        }
        // The largest coefficient field, with the sign and a biased exponent
        // of five.
        let head = U256::from(1 << (w + 5) | 3 << (w + 3) | 5 << 1 | 1);
        let long = head << t | ((one << t) - one);
        all.push((long, zero(true, self.etiny() + 5)));
        // One more than the largest payload.
        all.push((quiet | U256::from(self.ten(self.p - 1)), nan(U256::ZERO)));
        all
    }
}
