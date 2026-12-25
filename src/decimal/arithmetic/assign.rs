//! Decimal assignments own the left operand. Use its promoted coefficient
//! directly and keep the borrowed operations for special values.

use super::{Context, Decimal, Large, RESIDUE, Small};
use crate::{MAX_PRECISION, coeff::Coeff, limbs};

/// Add with the operator's unlimited context.
pub(crate) fn add_assign(x: &mut Decimal, y: &Decimal) {
    sum(x, y, false);
}

/// Subtract without changing the sign of a NaN.
pub(crate) fn sub_assign(x: &mut Decimal, y: &Decimal) {
    sum(x, y, true);
}

/// Take the previous coefficient only after ruling out special values
/// and shifts beyond the exact context's precision limit.
fn sum(x: &mut Decimal, y: &Decimal, subtract: bool) {
    let mut ctx = Context::UNLIMITED;
    let gap = x.exp - y.exp;
    if x.is_finite()
        && y.is_finite()
        && gap.unsigned_abs() <= MAX_PRECISION as u64
        && let Large(a) = &mut x.coeff
    {
        let opposite = x.neg ^ y.neg ^ subtract;
        let (q, reversed) = Coeff::accumulate(core::mem::take(a), &y.coeff, gap, opposite);
        // Exact cancellation under the operator's rounding mode is +0.
        let neg = (x.neg ^ reversed) && q != Small(0);
        *x = ctx.finish(Decimal::raw(neg, q, x.exp.min(y.exp)), false);
    } else {
        *x = ctx.sum(x, y, subtract);
    }
}

/// Inline factors need at most 76 digits in the two-word kernel.
/// Away from the exponent limits the exact context has no work to do.
pub(crate) fn mul_assign(x: &mut Decimal, y: &Decimal) {
    let mut ctx = Context::UNLIMITED;
    let exp = x.exp + y.exp;
    if let (Small(a), Small(b)) = (&x.coeff, &y.coeff)
        && x.is_finite()
        && y.is_finite()
        && (ctx.emin..=ctx.emax - 75).contains(&exp)
        && let Some(product) = Coeff::short_product(*a, *b)
    {
        x.coeff = product;
        x.neg ^= y.neg;
        x.exp = exp;
    } else if x.is_finite()
        && y.is_finite()
        && !y.is_zero()
        && let Large(a) = &mut x.coeff
    {
        let q = Coeff::product_owned(core::mem::take(a), &y.coeff);
        *x = ctx.finish(Decimal::raw(x.neg ^ y.neg, q, exp), false);
    } else {
        *x = ctx.multiply(x, y);
    }
}

/// Divide a scaled inline coefficient by a two-limb divisor. The scale
/// gives 17 or 18 quotient digits, so a single quotient word suffices.
/// The normalized dividend therefore fits three limbs and its upper two
/// are strictly less than the normalized divisor.
#[inline]
const fn short_quotient(a: u128, b: u128, scale: u64) -> (Coeff, bool) {
    const _: () = assert!(Context::DEFAULT.p + 2 <= 19);
    let ([lo, mid], hi) = limbs::scale(limbs::unpair(a), scale, 0);
    let shift = b.leading_zeros();
    let d = b << shift;
    // b exceeds u64::MAX, so the shift is less than one limb.
    let top = (limbs::pair([mid, hi]) << shift) | (((lo as u128) << shift) >> 64);
    let (q, rem) = limbs::three_by_two(top, lo << shift, d, limbs::inverse_pair(d));
    (Small(q as u128), rem != 0)
}

/// Reuse a promoted dividend for the remainder. For inline operands of
/// similar width, one division supplies both the guard digits and sticky bit.
pub(crate) fn div_assign(x: &mut Decimal, y: &Decimal) {
    let mut ctx = Context::DEFAULT;
    if !x.is_finite() || !y.is_finite() || y.is_zero() || x.is_zero() {
        *x = ctx.divide(x, y);
        return;
    }
    let shift = ctx.p as i64 + 1 + y.precision() as i64 - x.precision() as i64;
    let (mut q, sticky) = if let Large(a) = &mut x.coeff {
        Coeff::quotient_owned(core::mem::take(a), &y.coeff, shift)
    } else if let (Small(a), Small(b)) = (&x.coeff, &y.coeff)
        && *b > u64::MAX as u128
        && shift >= 0
        && let Some(&scale) = limbs::TEN.get(shift as usize)
    {
        short_quotient(*a, *b, scale)
    } else {
        *x = ctx.divide(x, y);
        return;
    };
    let mut exp = x.exp - y.exp - shift;
    if !sticky && shift > 0 {
        exp += q.strip(shift as usize) as i64;
    }
    *x = ctx.finish(Decimal::raw(x.neg ^ y.neg, q, exp), sticky);
}

/// Preserve the sign and preferred exponent of the truncating remainder.
/// The general path handles very distant operands without expanding them.
pub(crate) fn rem_assign(x: &mut Decimal, y: &Decimal) {
    let mut ctx = Context::UNLIMITED;
    let gap = x.exp - y.exp;
    let delta = x.adjusted() - y.adjusted();
    if x.is_finite()
        && y.is_finite()
        && !y.is_zero()
        && gap < RESIDUE
        && delta < ctx.p as i64
        && let Large(a) = &mut x.coeff
    {
        // Even an unchanged remainder must pass the context's exponent limits.
        let words = core::mem::take(a);
        let q = if gap <= 0 && delta < 0 {
            Large(words)
        } else {
            Coeff::remainder_owned(words, &y.coeff, gap)
        };
        *x = ctx.finish(Decimal::raw(x.neg, q, x.exp.min(y.exp)), false);
    } else {
        *x = ctx.remainder(x, y, false);
    }
}

#[cfg(test)]
mod tests {
    use super::{Decimal, Large};
    use crate::BigUint;

    fn pointer(x: &Decimal) -> Option<*const u64> {
        match &x.coeff {
            Large(a) => Some(a.as_ptr()),
            _ => None,
        }
    }

    #[test]
    fn stable_allocation() {
        let n = BigUint::from(10u8).pow(99);
        let mut x = Decimal::from(&n * 3u8);
        let ptr = pointer(&x);
        assert!(ptr.is_some());
        let y = Decimal::from(&n * 8u8);
        x -= &y;
        assert_eq!(pointer(&x), ptr);
        x += y;
        assert_eq!(pointer(&x), ptr);
        x *= Decimal::from(2);
        assert_eq!(pointer(&x), ptr);
        x %= Decimal::from(&n * 4u8);
        assert_eq!(pointer(&x), ptr);
        assert_eq!(x, Decimal::from(n * 2u8));
        x /= Decimal::from(3);
        assert!(pointer(&x).is_none());
    }
}
