//! On-demand reduction for large radian arguments. Compute only
//! the quadrant and fractional quarter-turns. The function series never
//! sees the exponent-sized integers. Short coefficients use a packed
//! reciprocal window. Long inputs retain the binary splitting fallback.

use num_integer::Integer;
use num_traits::{One, ToPrimitive, Zero};

use crate::{Bid256, BigInt, BigUint, coeff::ten};

/// Chudnovsky series constants. With the k-th unsigned weight
/// w(k) = (6k)! / ((3k)! k!^3 640320^(3k)), the alternating sum
/// S = sum (-1)^k w(k) (A+B k) equals 213440 sqrt(10005) * 2/pi.
const A: u64 = 13_591_409;
/// Slope of the linear factor in S.
const B: u64 = 545_140_134;
/// Denominator of the ratio of consecutive weights, before k cubed.
const C: u64 = 10_939_058_860_032_000;

/// Binary splitting over [lo,hi). P/Q is the product of weight ratios,
/// T/Q the weighted sum relative to the preceding term, starting positive.
/// Each ratio is below 72/C < 2^-47. All sums below are positive, and
/// the index bound (under 120000) keeps the cubic factors in u64.
fn split(lo: u64, hi: u64) -> (BigUint, BigUint, BigUint) {
    if hi - lo == 1 {
        if lo == 0 {
            return (BigUint::one(), BigUint::one(), A.into());
        }
        let p = BigUint::from((6 * lo - 5) * (2 * lo - 1) * (6 * lo - 1));
        let q = BigUint::from(lo * lo * lo) * C;
        let t = &p * (A + B * lo);
        return (p, q, t);
    }
    let mid = (lo + hi) / 2;
    let (p, q, t) = split(lo, mid);
    let (u, v, s) = split(mid, hi);
    let left = t * &v;
    let right = &p * s;
    let sum = if (mid - lo) & 1 == 0 {
        left + right
    } else {
        left - right
    };
    (p * u, q * v, sum)
}

/// Q and T with pi = 426880 sqrt(10005) Q / T to at least `bits` bits.
pub(super) fn chudnovsky(bits: usize) -> (BigUint, BigUint) {
    let (_, q, t) = split(0, (bits as u64 + 64).div_ceil(47) + 1);
    (q, t)
}

/// Candidate for 2^(2k) / (q sqrt(10005)) with q normalized to k bits.
/// Double the precision with Newton's inverse-square-root iteration.
/// The caller checks the final candidate independently of convergence.
fn inverse(q: &BigUint, k: usize) -> Option<BigUint> {
    if k <= 64 {
        return Some(((BigUint::one() << (4 * k)) / (q * q * 10005u32)).sqrt());
    }
    let half = k.div_ceil(2) + 8;
    let r = inverse(&(q >> (k - half)), half)?;
    // Keep sixteen fractional guard bits while squaring the product.
    let z = (q * &r) >> (half - 16);
    let step = (&z * &z * 10005u32) >> (k + 32);
    let three = BigUint::from(3u32) << k;
    if step >= three {
        return None;
    }
    Some((r * (three - step)) >> (half + 1))
}

/// Return M with |M - 2^k * 2/pi| < 32. The final square comparison
/// bounds the error even if the Newton approximation lost precision.
fn reciprocal(k: usize) -> Option<BigUint> {
    let n = (k as u64 + 64).div_ceil(47) + 1;
    let (p, q, t) = split(0, n);
    let shift = usize::try_from(q.bits()).ok()?.checked_sub(k)?;
    // The first omitted term in numerator units is smaller than
    // P*(A+B*n). Verify that it is below one truncated unit.
    if (p * (A + B * n)).bits() > shift as u64 {
        return None;
    }
    let q = q >> shift;
    let t = t >> shift;
    // Normalize with sixteen extra bits. Multiplication by t/2^k
    // and division by 213440 can amplify the final Newton truncation.
    let m = ((&t * inverse(&(&q << 16usize), k + 16)?) >> (k + 16)) / 213440u32;
    if m.bits() > k as u64 || t.is_zero() {
        return None;
    }
    let z = (&m * &q) >> k;
    let square = &z * &z * (213440u64 * 213440 * 10005);
    let target = &t * &t;
    let residual = if square > target {
        square - target
    } else {
        target - square
    };
    // L = 213440 sqrt(10005) > 2^24. Thus |L*z-t| <= 2^27
    // by factoring the difference of squares. Restoring the discarded
    // parts of q, t, z and the series tail costs < 2L+2 more units.
    // Since the untruncated q is >= 2^(k-1), 32 units suffice.
    (residual <= t << 27usize).then_some(m)
}

/// Nearest quadrant modulo four and the signed deviation in units
/// of 10^-places quarter-turns. Reject an ambiguous quotient *before*
/// reducing it modulo four. Bound work before expanding a runtime scale.
pub(super) fn reduce(coeff: &BigUint, exp: i64, places: usize) -> Option<(u8, BigInt)> {
    if !(-100_000..=Bid256::EMAX).contains(&exp) || places > 100_000 || coeff.is_zero() {
        return None;
    }
    // Limit the total bit length too, including the caller's coefficient.
    // log2(10) < 10/3. This caps the split at fewer than 120000 terms.
    if coeff.bits() > ((Bid256::EMAX - exp + 1) as u64 * 10).div_ceil(3) {
        return None;
    }
    let lower = if let Some(q) = super::window::scaled(coeff, exp, places) {
        q
    } else {
        full(coeff, exp, places)?
    };
    center(lower, places)
}

/// Use an exponent-sized reciprocal when the packed window is insufficient.
fn full(coeff: &BigUint, exp: i64, places: usize) -> Option<BigUint> {
    // A long Decimal coefficient may already hold the integer part
    // and some fractional digits. Cutting excess decimals here loses
    // less than one working unit of phase because 2/pi < 1.
    let shift = exp + places as i64;
    let numerator = if shift < 0 {
        coeff / ten((-shift) as usize)
    } else {
        coeff * ten(shift as usize)
    };
    if numerator.is_zero() {
        return None;
    }
    let bits = usize::try_from(numerator.bits()).ok()? + 48;
    let m = reciprocal(bits)?;
    let product = m * &numerator;
    let error = numerator << 5usize;
    if product < error {
        return None;
    }
    let lower = (&product - &error) >> bits;
    if (&product + error) >> bits != lower {
        return None;
    }
    Some(lower)
}

/// Both paths supply the scaled floor up to a multiple of four quadrants.
fn center(lower: BigUint, places: usize) -> Option<(u8, BigInt)> {
    let scale = ten(places);
    let (q, r) = lower.div_rem(&scale);
    let quadrant = (q % 4u32).to_u8()?;
    if (&r << 1usize) > scale {
        Some(((quadrant + 1) & 3, BigInt::from(r) - BigInt::from(scale)))
    } else {
        Some((quadrant, r.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::{center, full};
    use crate::{coeff::ten, math::window};

    #[test]
    fn packed_phase_matches_full_at_every_alignment() {
        let c = ten(70) - 1u32;
        for exp in 1024..1024 + 19 {
            let direct = full(&c, exp, 256).unwrap();
            let packed = window::scaled(&c, exp, 256).unwrap();
            assert_eq!(center(packed, 256), center(direct, 256), "exp={exp}");
        }
    }

    #[test]
    fn fallback_for_long_windows() {
        let c = ten(70) - 1u32;
        assert!(window::scaled(&c, 1024, 4100).is_none());
        let expected = center(full(&c, 1024, 4100).unwrap(), 4100);
        assert!(expected.is_some());
        assert_eq!(super::reduce(&c, 1024, 4100), expected);
    }
}
