//! Fixed-point evaluation for precisions beyond the word kernels.
//!
//! One unit is 2^-bits, so products need a shift instead of a division.
//! Series use rectangular splitting: about 2 sqrt(n) full products for n
//! terms, and word-sized multipliers for the rest. Logarithms and
//! arctangents invert the exponential and the sine with a third-order
//! Newton step, starting from a result of the word kernel.
//! See Smith, "Efficient multiple-precision evaluation of elementary
//! functions" (1989), and Brent and Zimmermann, "Modern Computer
//! Arithmetic", chapter 4.

use alloc::vec::Vec;

use num_integer::Integer;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::{
    BigInt, BigUint, Decimal, MAX_EXPONENT,
    coeff::{root, ten},
    elementary::approx::seed,
};

/// Bits of each packed constant.
const PACKED: usize = 34048;

/// Constants below one, in the order of the packed file.
#[derive(Clone, Copy, Debug)]
enum Constant {
    /// ln(2)
    Ln2,
    /// ln(10) / 4
    Ln10,
    /// pi / 4
    Pi,
}

/// Leading bits of a packed constant.
fn packed(which: Constant, bits: usize) -> Option<BigUint> {
    let data = include_bytes!("constants.bin")
        .as_chunks::<{ PACKED / 8 }>()
        .0
        .get(which as usize)?;
    // Skip whole bytes before building the integer.
    let skip = PACKED.checked_sub(bits)?;
    let tail = data.get(skip / 8..)?;
    Some(BigUint::from_bytes_le(tail) >> (skip % 8))
}

/// Sum of 1 / ((2k+1) q^(2k+1)) over [lo, hi) as (b, p, t) with value
/// t / (b p), relative to the preceding power of q.
fn atanh_split(q: u64, lo: u64, hi: u64) -> (BigUint, BigUint, BigUint) {
    if hi - lo == 1 {
        let p = if lo == 0 { q } else { q * q };
        return ((2 * lo + 1).into(), p.into(), BigUint::one());
    }
    let mid = lo.midpoint(hi);
    let (b, p, t) = atanh_split(q, lo, mid);
    let (c, r, u) = atanh_split(q, mid, hi);
    let t = t * &c * &r + &b * u;
    (b * c, p * r, t)
}

/// atanh(1/q) in units of 2^-bits.
fn atanh_inverse(q: u64, bits: usize) -> BigUint {
    let n = bits as u64 / (2 * u64::from(q.ilog2())) + 1;
    let (b, p, t) = atanh_split(q, 0, n);
    (t << bits) / (b * p)
}

/// Evaluate a constant beyond the packed precision.
fn computed(which: Constant, bits: usize) -> BigUint {
    // Machin-like identities for ln(2) and ln(10), each with three
    // smooth denominators. Sixteen guard bits absorb the multipliers.
    let wide = bits + 16;
    let z = match which {
        Constant::Ln2 => {
            atanh_inverse(26, wide) * 18u8 + atanh_inverse(8749, wide) * 8u8
                - atanh_inverse(4801, wide) * 2u8
        }
        Constant::Ln10 => {
            (atanh_inverse(31, wide) * 46u8
                + atanh_inverse(49, wide) * 34u8
                + atanh_inverse(161, wide) * 20u8)
                >> 2
        }
        Constant::Pi => {
            let (q, t) = super::phase::chudnovsky(wide);
            let (scale, _) = root(&(BigUint::from(10005u32) << (2 * wide)));
            (scale * 106_720u32 * q) / t
        }
    };
    z >> 16
}

/// Integer fixed-point workspace. One unit is 2^-bits. Only the final
/// conversion back to Decimal uses the caller's exponent limits or flags.
#[derive(Clone, Copy, Debug)]
pub(super) struct Work {
    /// Fractional decimal digits promised to the caller.
    pub(super) places: usize,
    /// Fractional bits carried by every scaled integer. There are at least
    /// 64 more than the decimal places need.
    bits: usize,
}

impl Work {
    /// Choose a common scale once for all intermediate results.
    pub(super) const fn new(places: usize) -> Self {
        Self {
            // 3402/1024 exceeds log2(10).
            bits: places * 3402 / 1024 + 65,
            places,
        }
    }

    /// The same workspace at another scale.
    const fn at(self, bits: usize) -> Self {
        Self { bits, ..self }
    }

    /// Fractional bits of the scale.
    pub(super) const fn bits(&self) -> usize {
        self.bits
    }

    /// Unit value one.
    pub(super) fn one(&self) -> BigInt {
        BigInt::one() << self.bits
    }

    /// Convert to the working scale, truncating excess fractional digits.
    pub(super) fn fixed(&self, x: &Decimal) -> BigInt {
        let z = if x.exp >= 0 {
            (x.coefficient() * ten(x.exp as usize)) << self.bits
        } else {
            // Digits after this many places are worth less than one unit,
            // because 309/1024 exceeds log10(2). Drop them first, so that the
            // power of five follows the workspace instead of the exponent.
            let places = (self.bits * 309 / 1024 + 1) as i64;
            let n = (-x.exp).min(places);
            let m = x.coeff.discard(-x.exp - n, false).0.big();
            // Cancel the factor of two in the power of ten.
            let n = n as usize;
            (m << (self.bits - n)) / num_traits::Pow::pow(BigUint::from(5u8), n)
        };
        let z = BigInt::from(z);
        if x.neg { -z } else { z }
    }

    /// Convert to the promised number of decimal places.
    pub(super) fn decimal(&self, v: &BigInt) -> Decimal {
        let mut z = Decimal::from(self.integer(v, self.places));
        z.exp = -(self.places as i64);
        z
    }

    /// Integer part of v 10^places, truncated toward zero.
    pub(super) fn integer(&self, v: &BigInt, places: usize) -> BigInt {
        // 10^n / 2^bits = 5^n / 2^(bits - n), and bits > places.
        let five = num_traits::Pow::pow(BigUint::from(5u8), places);
        let z = BigInt::from((v.magnitude() * five) >> (self.bits - places));
        if v.is_negative() { -z } else { z }
    }

    /// Convert an integer in units of 10^-places.
    pub(super) fn rescaled(&self, v: &BigInt, places: usize) -> BigInt {
        (v << self.bits) / BigInt::from(ten(places))
    }

    /// Whether |v| is certainly below 10^-n.
    pub(super) fn below(&self, v: &BigInt, n: usize) -> bool {
        // 3402/1024 exceeds log2(10).
        v.bits() + (n * 3402 / 1024 + 1) as u64 <= self.bits as u64
    }

    /// Multiply two scaled integers and restore the original scale.
    pub(super) fn mul(&self, a: &BigInt, b: &BigInt) -> BigInt {
        self.rescale(a * b)
    }

    /// Restore the scale of a product or of a sum of products.
    pub(super) fn rescale(&self, v: BigInt) -> BigInt {
        v >> self.bits
    }

    /// Divide by a nonzero scaled integer, truncating toward zero.
    pub(super) fn div(&self, a: &BigInt, b: &BigInt) -> BigInt {
        (a << self.bits) / b
    }

    /// Compute the nonnegative root of a nonnegative scaled integer.
    pub(super) fn sqrt(&self, a: &BigInt) -> BigInt {
        root(&(a.magnitude() << self.bits)).0.into()
    }

    /// Read a constant or evaluate it, times a power of two.
    fn constant(&self, which: Constant, shift: usize) -> BigInt {
        let bits = self.bits + shift;
        packed(which, bits)
            .unwrap_or_else(|| computed(which, bits))
            .into()
    }

    /// Natural logarithm of ten.
    pub(super) fn ln10(&self) -> BigInt {
        self.constant(Constant::Ln10, 2)
    }

    /// Natural logarithm of two.
    pub(super) fn ln2(&self) -> BigInt {
        self.constant(Constant::Ln2, 0)
    }

    /// Circle constant.
    pub(super) fn pi(&self) -> BigInt {
        self.constant(Constant::Pi, 2)
    }

    /// Sum (±z)^j / (d(1) d(2) ... d(j)) from j = 0 for 0 <= z <= 1/2,
    /// where every d(j) is at least j.
    ///
    /// Split the terms into rows of m. The rows share the powers below z^m
    /// and combine by Horner's rule. Denominators accumulate in a word, so
    /// most terms cost one multiplication by a word. Each product and each
    /// division truncates by less than one unit, and all later factors are
    /// at most one half per term.
    fn series(&self, z: &BigInt, alternate: bool, d: impl Fn(u64) -> u64) -> BigInt {
        // Count terms from the leading bits of z and d.
        let small = (self.bits as u64).saturating_sub(z.bits()).max(1);
        let mut n = 1u64;
        let mut size = 0;
        while size <= self.bits as u64 {
            size += small + u64::from(d(n).ilog2());
            n += 1;
        }
        let m = (n.isqrt().max(1)) as usize;
        let mut powers = Vec::with_capacity(m + 1);
        powers.push(self.one());
        for i in 0..m {
            let next = powers.get(i).map(|p| self.mul(p, z)).unwrap_or_default();
            powers.push(next);
        }
        let row = powers.pop().unwrap_or_default();
        let mut sum = BigInt::ZERO;
        let mut scale = 1u64;
        for j in (0..n).rev() {
            let f = d(j + 1);
            scale = match scale.checked_mul(f) {
                Some(s) => s,
                None => {
                    sum /= scale;
                    f
                }
            };
            let i = j as usize % m;
            if let Some(p) = powers.get(i) {
                if alternate && j & 1 != 0 {
                    sum -= p * scale;
                } else {
                    sum += p * scale;
                }
            }
            if i == 0 && j > 0 {
                sum = self.mul(&sum, &row);
            }
        }
        sum / scale
    }

    /// Halvings that balance the squarings against the series.
    fn halvings(&self) -> usize {
        self.bits.cbrt_estimate() + 2
    }

    /// exp(r) - 1 for 0 <= r < 4.
    fn exp_m1(&self, r: &BigInt) -> BigInt {
        // u -> u (2 + u) doubles the argument of exp - 1 and at most
        // doubles its relative error. Sixteen bits cover the series.
        let k = self.halvings();
        let w = self.at(self.bits + k + 16);
        let t = r << 16usize;
        let sum = w.series(&t, false, |j| j);
        let mut u = sum - w.one();
        for _ in 0..k {
            u = (&u << 1usize) + w.mul(&u, &u);
        }
        u >> (k + 16)
    }

    /// Reduce by ln(10), evaluate the exponential series and restore the
    /// exponent.
    pub(super) fn exp(&self, x: &BigInt) -> Decimal {
        // Write x = power × ln(10) + r, with 0 <= r < ln(10).
        let ln10 = self.ln10();
        let (power, r) = x.div_mod_floor(&ln10);
        let power = power
            .to_i64()
            .unwrap_or(if x.is_negative() { i64::MIN } else { i64::MAX })
            .clamp(-2 * MAX_EXPONENT, 2 * MAX_EXPONENT);
        let mut z = self.decimal(&(self.exp_m1(&r) + self.one()));
        z.exp += power;
        z
    }

    /// Working precisions for a third-order iteration, largest first.
    ///
    /// A step triples the number of correct bits. It starts from a third of
    /// the bits that it has to deliver, and 12 more for rounding errors.
    ///
    /// The seed has 300 bits but reads only the leading 256 of its operand.
    /// An operand of up to ten has four of them before the point, which
    /// leaves 252 correct places. Rely on 240. A step from fewer bits than it
    /// needs falls short, and each later one triples the loss.
    fn schedule(&self) -> Vec<usize> {
        let mut steps = Vec::new();
        let mut bits = self.bits;
        while bits > 240 {
            steps.push(bits);
            bits = bits / 3 + 12;
        }
        steps
    }

    /// Leading four words of a positive fixed-point number.
    fn lead(&self, x: &BigInt) -> ([u64; 4], i64) {
        let shift = x.bits().saturating_sub(256);
        let mut words = [0; 4];
        for (w, d) in words
            .iter_mut()
            .zip((x.magnitude() >> shift).iter_u64_digits())
        {
            *w = d;
        }
        (words, shift as i64 - self.bits as i64)
    }

    /// Place a five-word seed at the working scale.
    fn plant(&self, seed: Option<([u64; 5], i64)>) -> BigInt {
        let Some((words, e)) = seed else {
            return BigInt::ZERO;
        };
        let mut bytes = [0; 40];
        for (b, w) in bytes.as_chunks_mut::<8>().0.iter_mut().zip(words) {
            *b = w.to_le_bytes();
        }
        let z = BigInt::from(BigUint::from_bytes_le(&bytes));
        let shift = e - 320 + self.bits as i64;
        if shift >= 0 {
            z << shift as usize
        } else {
            z >> shift.unsigned_abs() as usize
        }
    }

    /// Natural logarithm of m for 1 <= m <= 10.
    ///
    /// With E = exp(y), y + 2 (m - E)/(m + E) leaves a twelfth of the
    /// cubed error, so each step triples the number of correct bits.
    pub(super) fn ln_mantissa(&self, m: &BigInt) -> BigInt {
        let (lead, e) = self.lead(m);
        let mut y = self.plant(seed::ln(lead, e));
        for bits in self.schedule().into_iter().rev() {
            let w = self.at(bits);
            let drop = self.bits - bits;
            let a = m >> drop;
            let x = &y >> drop;
            let b = w.exp_m1(&x.max(BigInt::ZERO)) + w.one();
            let step = w.div(&(&a - &b), &(a + b)) << 1usize;
            y += step << drop;
        }
        y
    }

    /// Combine a normalized logarithm and its base-ten exponent contribution.
    pub(super) fn ln(&self, x: &Decimal) -> BigInt {
        let mut m = x.abs();
        let e = m.adjusted();
        m.exp -= e;
        let z = self.ln_mantissa(&self.fixed(&m));
        if e == 0 {
            return z;
        }
        z + self.ln10() * e
    }

    /// Sine and cosine of 0 <= r < 1.
    ///
    /// Halve the angle k times and sum v = 1 - cos(t). Doubling takes v to
    /// 2 v (2 - v) without cancellation. The sine follows from
    /// sin² = v (2 - v). Its error grows by 2^k at each of those steps.
    fn sin_cos_fraction(&self, r: &BigInt) -> (BigInt, BigInt) {
        // A small angle needs fewer halvings, and none at all below 2^-k.
        let zeros = self.bits - usize::try_from(r.bits()).unwrap_or(0).min(self.bits);
        let k = self.halvings().saturating_sub(zeros);
        let w = self.at(self.bits + 3 * k + 16);
        // r / 2^k at the wider scale.
        let t = r << (2 * k + 16);
        let z = w.mul(&t, &t);
        let mut v = w.mul(&z, &w.series(&z, true, |j| (2 * j + 1) * (2 * j + 2))) >> 1usize;
        let sin = if k == 0 {
            w.mul(&t, &w.series(&z, true, |j| 2 * j * (2 * j + 1)))
        } else {
            for _ in 0..k {
                v = (&v << 2usize) - (w.mul(&v, &v) << 1usize);
            }
            w.sqrt(&((&v << 1usize) - w.mul(&v, &v)))
        };
        let drop = 3 * k + 16;
        (sin >> drop, (w.one() - v) >> drop)
    }

    /// Evaluate both functions at a reduced angle |r| < 1 and restore the
    /// quadrant.
    pub(super) fn quadrant(&self, r: &BigInt, quadrant: u8) -> (BigInt, BigInt) {
        let (s, c) = self.sin_cos_fraction(&r.abs());
        let s = if r.is_negative() { -s } else { s };
        match quadrant {
            0 => (s, c),
            1 => (c, -s),
            2 => (-s, -c),
            _ => (-c, s),
        }
    }

    /// Compute both functions after a single quadrant reduction.
    pub(super) fn sin_cos(&self, x: &BigInt) -> (BigInt, BigInt) {
        let half = self.pi() >> 1usize;
        // Choose the nearest multiple of pi/2. Keep the quotient as a
        // BigInt until the quadrant is known, even for large arguments.
        let q = (x + (&half >> 1usize)).div_floor(&half);
        let r = x - &q * &half;
        self.quadrant(&r, q.mod_floor(&BigInt::from(4)).to_u8().unwrap_or(3))
    }

    /// Arctangent of a nonnegative argument.
    ///
    /// For an estimate y with sine s and cosine c, the remaining angle has
    /// tangent (z c - s) / (c + z s). Its cube is the error of one step.
    pub(super) fn atan_pos(&self, z: &BigInt) -> BigInt {
        if z.is_zero() {
            return BigInt::ZERO;
        }
        let invert = *z > self.one();
        let z = if invert { &self.div(&self.one(), z) } else { z };
        let (lead, e) = self.lead(z);
        let mut y = self.plant(seed::atan(lead, e));
        for bits in self.schedule().into_iter().rev() {
            let w = self.at(bits);
            let drop = self.bits - bits;
            let a = z >> drop;
            let (s, c) = w.sin_cos_fraction(&(&y >> drop).max(BigInt::ZERO));
            let step = w.div(&(w.mul(&a, &c) - &s), &(c + w.mul(&a, &s)));
            y += step << drop;
        }
        if invert { (self.pi() >> 1usize) - y } else { y }
    }
}

/// Integer estimate used to choose tuning parameters.
trait CubeRoot {
    /// Cube root rounded down.
    fn cbrt_estimate(self) -> usize;
}
impl CubeRoot for usize {
    fn cbrt_estimate(self) -> usize {
        num_integer::cbrt(self)
    }
}

#[cfg(test)]
mod tests {
    use num_traits::Signed;

    use super::{BigInt, Constant, PACKED, Work, computed, packed};
    use crate::Decimal;

    /// The logarithm and the arctangent stay within a few units at every
    /// width. The first Newton step depends on the width, so that a seed with
    /// fewer correct bits than assumed shows only at some of them.
    #[test]
    fn inverse_functions_at_every_width() {
        let args = ["1.21", "6.4", "9.99"].map(|x| x.parse::<Decimal>().unwrap());
        let ratios = ["0.93", "0.37", "0.011"].map(|x| x.parse::<Decimal>().unwrap());
        // The seed is too short if repeated division by three ends just above
        // the limit of the schedule. That happens around 210, 670, 2050 and
        // 6200 places. Test all widths at the first of these, from the 32
        // guard digits that every workspace has, and some at the others.
        let widths = (32..260).chain((640..720).step_by(3)).chain([2117, 6370]);
        for places in widths {
            let w = Work::new(places);
            // With 40 more places, the error of the reference does not show.
            let v = Work::new(places + 40);
            let drop = v.bits - w.bits;
            let check = |x: &Decimal, f: fn(&Work, &BigInt) -> BigInt| {
                let error = (f(&v, &v.fixed(x)) >> drop) - f(&w, &w.fixed(x));
                // The largest error found is 3 units. The rounding test
                // of the context allows for 10^12.
                assert!(error.abs() <= BigInt::from(8), "{x} {places}: {error}");
            };
            for x in &args {
                check(x, Work::ln_mantissa);
            }
            for x in &ratios {
                check(x, Work::atan_pos);
            }
        }
    }

    /// Two unrelated evaluations agree with the generated file.
    #[test]
    fn constants_match() {
        for which in [Constant::Ln2, Constant::Ln10, Constant::Pi] {
            for bits in [64, 1000, 4097, PACKED - 8] {
                let a = packed(which, bits).unwrap();
                let b = computed(which, bits);
                let d = if a > b { a - b } else { b - a };
                assert!(d.bits() <= 1, "{which:?} at {bits} bits: {d}");
            }
            assert!(packed(which, PACKED + 1).is_none());
        }
    }
}
