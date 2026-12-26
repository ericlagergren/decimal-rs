//! Seekable decimal windows of 1/(2π). This module is built only with
//! alloc. Each word packs 19 consecutive decimal digits in little-endian
//! byte order, most significant word first. See tools/turns.py.

use num_integer::Integer;
use ruint::aliases::U1024;

use crate::{BigUint, coeff::ten};

/// Word radix. A word fits even if all nineteen digits are nines.
const BASE: u64 = 10_000_000_000_000_000_000;

/// Select complete words covering [exp, exp + digits). Return the number
/// of extra digits at the right. At most 18 extra digits occur at either
/// end. The prefix represents whole turns after multiplication by 10^exp.
fn words(exp: usize, digits: usize) -> Option<(impl Iterator<Item = u64>, usize)> {
    let start = exp / 19;
    let end = exp.checked_add(digits)?.div_ceil(19);
    let data = include_bytes!("turns.bin").as_chunks::<8>().0;
    let slice = data.get(start..end)?;
    let tail = end * 19 - exp - digits;
    Some((slice.iter().copied().map(u64::from_le_bytes), tail))
}

/// Keep the same 210-place scale as the wide fixed reduction kernel.
/// Before dropping the trailing digits, the accumulator
/// holds at most 246 decimal digits. Keep up to 18 leading digits of
/// whole turns. Multiplication by four and even a 77-digit coefficient
/// then needs at most 306 digits, still within U1024.
pub(crate) fn fixed(exp: i64) -> Option<U1024> {
    let (chunks, tail) = words(usize::try_from(exp).ok()?, 210)?;
    let mut m = U1024::ZERO;
    for word in chunks {
        m = m * U1024::from(BASE) + U1024::from(word);
    }
    Some(m / U1024::from(10u64.pow(tail as u32)))
}

/// Compute floor(4 * coefficient * fractional_turns * 10^places)
/// modulo whole turns. If W is the selected digit string and D the
/// discarded scale, the exact value (up to whole turns) lies between
/// 4*c*W/D and 4*c*(W+1)/D. Require the same floor at both endpoints.
pub(super) fn scaled(coeff: &BigUint, exp: i64, places: usize) -> Option<BigUint> {
    let exp = usize::try_from(exp).ok()?;
    // log10(2) < 1/3. Bound sequential word assembly for long Decimal
    // coefficients or very high precision. The general reducer handles those.
    let guard = usize::try_from(coeff.bits().div_ceil(3)).ok()? + 20;
    let digits = places + guard;
    if digits > 4096 {
        return None;
    }
    let (chunks, tail) = words(exp, digits)?;
    let mut w = BigUint::ZERO;
    for word in chunks {
        w *= BASE;
        w += word;
    }
    let factor = coeff << 2usize;
    let divisor = ten(guard + tail);
    let (q, r) = (w * &factor).div_rem(&divisor);
    (r + factor < divisor).then_some(q)
}

#[cfg(test)]
mod tests {
    use ruint::aliases::U1024;

    use crate::elementary::constants::TURNS;

    #[test]
    fn compact_prefix_matches_every_alignment() {
        let unit = U1024::from(10).pow(U1024::from(210));
        for exp in 32772..=32790 {
            let expected = TURNS.iter().skip(exp).take(210).fold(U1024::ZERO, |x, d| {
                x * U1024::from(10) + U1024::from(d - b'0')
            });
            assert_eq!(
                super::fixed(exp as i64).unwrap() % unit,
                expected,
                "exp={exp}"
            );
        }
        assert!(super::fixed(-1).is_none());
        assert!(super::fixed(i64::MAX).is_none());
    }
}
