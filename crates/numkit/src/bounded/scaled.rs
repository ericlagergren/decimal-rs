//! Round to a fixed quantum before checking the destination's signed range.

#[cfg(verus_keep_ghost)]
use vstd::prelude::{SpecAdd, SpecOrd};

use super::Value;
#[cfg(verus_keep_ghost)]
use crate::contract;
use crate::{ConversionError, Rounding};

impl Value {
    /// Convert to a fixed scale, rejecting discarded nonzero digits in exact mode.
    /// A sticky input needs an explicit guard digit below that scale unless
    /// the coefficient or exponent already forces unsigned overflow.
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(result =>
        requires contract::scale_input(self, scale),
        ensures contract::scale_result(self, scale, mode, result),
    ))]
    pub(crate) const fn scaled(
        self,
        scale: i32,
        mode: Option<Rounding>,
    ) -> Result<u128, ConversionError> {
        if self.exact_zero() {
            return Ok(0);
        }
        #[cfg(verus_keep_ghost)]
        vstd::prelude::proof! {
            if self.e + scale >= 0 { contract::scale_product(self, scale); }
        }
        // Check before adding so even an extreme exponent cannot overflow.
        if self.e > 38 - scale as i64 {
            return Err(ConversionError::Range);
        }
        // Below -154 every U512 is strictly below half a quantum.
        // Compare before adding so i64::MIN and negative scales are safe.
        let k = if self.e < -154 - scale as i64 {
            -155
        } else {
            self.e + scale as i64
        };
        let n = if k < 0 { -k } else { 0 };
        let (q, lost, half) = self.cut_word(n);
        #[cfg(verus_keep_ghost)]
        vstd::prelude::proof! {
            contract::scale_cut(self, scale, n);
        }
        let Some(m) = q else {
            return Err(ConversionError::Range);
        };
        if lost && mode.is_none() {
            return Err(ConversionError::Inexact);
        }
        if k > 0 {
            let d = crate::midpoint::power_of_ten(k as u32);
            return match m.checked_mul(d) {
                Some(product) => Ok(product),
                None => Err(ConversionError::Range),
            };
        }
        match mode {
            Some(r) if lost && r.increment(self.neg, (m % 10) as u8, half) => {
                match m.checked_add(1) {
                    Some(z) => Ok(z),
                    None => Err(ConversionError::Range),
                }
            }
            _ => Ok(m),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        ConversionError, Rounding,
        bounded::{Value, Wide, ten},
    };

    /// Exercise the actual narrowing and error precedence on each side
    /// of the largest representable quotient, including a sticky tie.
    #[test]
    fn scale_boundaries() {
        let max = Wide::from(u128::MAX);
        let ten = ten(1);
        for s in [i32::MIN, -32768, -1, 0, 1, 38, 39, 255, 32767, i32::MAX] {
            let e = -i64::from(s);
            let even = Some(Rounding::HalfEven);
            let below = Value::new(false, max * ten + Wide::ONE, e - 1);
            let tie = Value::new(false, max * ten + Wide::from(5), e - 1);
            let above = Value::new(false, (max + Wide::ONE) * ten + Wide::ONE, e - 1);
            assert_eq!(below.scaled(s, even), Ok(u128::MAX));
            assert_eq!(tie.scaled(s, even), Err(ConversionError::Range));
            assert_eq!(tie.scaled(s, None), Err(ConversionError::Inexact));
            assert_eq!(above.scaled(s, None), Err(ConversionError::Range));
            let mut v = Value::new(true, Wide::from(25), e - 1);
            assert_eq!(v.scaled(s, even), Ok(2));
            v.tail = true;
            assert_eq!(v.scaled(s, even), Ok(3));
            assert_eq!(v.scaled(s, Some(Rounding::Ceiling)), Ok(2));
            assert_eq!(v.scaled(s, Some(Rounding::Floor)), Ok(3));
            assert_eq!(
                Value::new(false, Wide::ONE, e + 38).scaled(s, None),
                Ok(10u128.pow(38))
            );
            assert_eq!(
                Value::new(false, Wide::from(4), e + 38).scaled(s, None),
                Err(ConversionError::Range)
            );
            assert_eq!(
                Value::new(true, Wide::ONE, i64::MAX).scaled(s, even),
                Err(ConversionError::Range)
            );
            assert_eq!(
                Value::new(true, Wide::ZERO, i64::MAX).scaled(s, None),
                Ok(0)
            );
            let small = Value::new(true, Wide::MAX, i64::MIN);
            assert_eq!(small.scaled(s, None), Err(ConversionError::Inexact));
            assert_eq!(small.scaled(s, even), Ok(0));
            assert_eq!(small.scaled(s, Some(Rounding::Up)), Ok(1));
        }
    }

    /// At these scales the repeating quotient has no guard digit left,
    /// but its integer part already exceeds the entire unsigned word.
    #[test]
    fn sticky_overflow_without_a_guard_digit() {
        use crate::Scaled128;

        let a = Scaled128::new(1, 0);
        let b = Scaled128::new(3, 0);
        let v = Value::quotient(a.fields(), b.fields(), 39);
        assert!(v.tail && v.m > Wide::from(u128::MAX));
        assert_eq!(v.e, -40);
        for s in [40, 41, i32::MAX] {
            assert_eq!(v.scaled(s, None), Err(ConversionError::Range));
            assert_eq!(
                a.checked_div_to(b, s, Rounding::Down),
                Err(ConversionError::Range)
            );
        }
        assert!(a.checked_div_to(b, 38, Rounding::Down).is_ok());
        let mut unit = Value::new(false, Wide::ONE, 0);
        unit.tail = true;
        assert_eq!(unit.scaled(39, None), Err(ConversionError::Range));
    }
}
