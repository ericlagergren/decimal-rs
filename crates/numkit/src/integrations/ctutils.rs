//! Constant-time selection for all fixed-width types, and comparison where
//! equal values have equal words. Arithmetic, conversion and formatting
//! still take time that depends on the operands.

use ::ctutils::{
    Choice, CtAssign, CtAssignSlice, CtEq, CtEqSlice, CtGt, CtLt, CtSelectUsingCtAssign,
};

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Bits96, Bits256, Compact64, DotNetDecimal, Dpd, Dpd32,
    Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric,
    NumericPrecision, Scaled96, Scaled128, Scaled256,
};

/// Select between raw words. Neither conversion can branch on the value.
macro_rules! assign {
    ([$($param:tt)*] $t:ty $(where $prec:ident)?, $to:expr, $from:expr) => {
        impl<$($param)*> CtAssign for $t $(where (): NumericPrecision<$prec>)? {
            #[inline]
            fn ct_assign(&mut self, src: &Self, choice: Choice) {
                let mut words = $to(*self);
                words.ct_assign(&$to(*src), choice);
                *self = $from(words);
            }
        }
        assign!(@derived [$($param)*] $t $(where $prec)?);
    };
    (@derived [$($param:tt)*] $t:ty $(where $prec:ident)?) => {
        impl<$($param)*> CtAssignSlice for $t $(where (): NumericPrecision<$prec>)? {}
        impl<$($param)*> CtSelectUsingCtAssign for $t $(where (): NumericPrecision<$prec>)? {}
    };
}

/// Compare unsigned keys in the numerical order of the coefficients.
macro_rules! compare {
    ([$($param:tt)*] $t:ty $(where $prec:ident)?, $key:expr) => {
        impl<$($param)*> CtEq for $t $(where (): NumericPrecision<$prec>)? {
            #[inline]
            fn ct_eq(&self, other: &Self) -> Choice {
                let (a, b) = ($key(*self), $key(*other));
                a.0.ct_eq(&b.0) & a.1.ct_eq(&b.1)
            }
        }
        impl<$($param)*> CtEqSlice for $t $(where (): NumericPrecision<$prec>)? {}
        impl<$($param)*> CtGt for $t $(where (): NumericPrecision<$prec>)? {
            #[inline]
            fn ct_gt(&self, other: &Self) -> Choice {
                let (a, b) = ($key(*self), $key(*other));
                a.0.ct_gt(&b.0) | (a.0.ct_eq(&b.0) & a.1.ct_gt(&b.1))
            }
        }
        impl<$($param)*> CtLt for $t $(where (): NumericPrecision<$prec>)? {
            #[inline]
            fn ct_lt(&self, other: &Self) -> Choice {
                other.ct_gt(self)
            }
        }
    };
}

/// Split a two's-complement integer and flip the sign bit, so that unsigned
/// order matches signed order.
const fn wide_key(words: [u64; 4]) -> (u128, u128) {
    let [a, b, c, d] = words;
    (
        ((d as u128) << 64 | c as u128) ^ (1 << 127),
        (b as u128) << 64 | a as u128,
    )
}

/// Repeat the sign bit without testing it. The width depends only on P.
fn extend<const P: i16, const S: i16>(x: Numeric<P, S>) -> [u64; 4]
where
    (): NumericPrecision<P>,
{
    let src = x.0.as_slice();
    let fill = src.last().map_or(0, |&b| (b as i8 >> 7) as u8);
    let mut bytes = [fill; 32];
    bytes.iter_mut().zip(src).for_each(|(dst, &b)| *dst = b);
    Bits256::from_le_bytes(bytes).into_limbs()
}

assign!([] Bits96, Bits96::to_le_bytes, Bits96::from_le_bytes);
assign!([] Bid32, Bid32::to_bits, Bid32::from_bits);
assign!([] Bid64, Bid64::to_bits, Bid64::from_bits);
assign!([] Bid96, Bid96::to_bits, Bid96::from_bits);
assign!([] Bid128, Bid128::to_bits, Bid128::from_bits);
assign!([] Bid256, |x: Bid256| x.to_bits().into_limbs(), |x| Bid256::from_bits(Bits256::from_limbs(x)));
assign!([] Dpd32, Dpd32::to_bits, Dpd32::from_bits);
assign!([] Dpd64, Dpd64::to_bits, Dpd64::from_bits);
assign!([] Dpd96, Dpd96::to_bits, Dpd96::from_bits);
assign!([] Dpd128, Dpd128::to_bits, Dpd128::from_bits);
assign!([] Dpd256, |x: Dpd256| x.to_bits().into_limbs(), |x| Dpd256::from_bits(Bits256::from_limbs(x)));
assign!([] Dpd<u32>, |x: Self| x.0, Dpd);
assign!([] Dpd<u64>, |x: Self| x.0, Dpd);
assign!([] Dpd<Bits96>, |x: Self| x.0, Dpd);
assign!([] Dpd<u128>, |x: Self| x.0, Dpd);
assign!([] Dpd<Bits256>, |x: Self| x.0.into_limbs(), |x| Dpd(Bits256::from_limbs(x)));
assign!([const S: i16] Fixed32<S>, Self::raw, Self::from_raw);
assign!([const S: i16] Fixed64<S>, Self::raw, Self::from_raw);
assign!([const S: i16] Fixed96<S>, |x: Self| x.0, Self);
assign!([const S: i16] Fixed128<S>, Self::raw, Self::from_raw);
assign!([const S: i16] Fixed256<S>, Self::raw, Self::from_raw);
assign!([] Compact64, Compact64::to_bits, Compact64::from_bits);
assign!([] DotNetDecimal, |x: Self| x.0, Self);

impl<const P: i16, const S: i16> CtAssign for Numeric<P, S>
where
    (): NumericPrecision<P>,
{
    #[inline]
    fn ct_assign(&mut self, src: &Self, choice: Choice) {
        self.0.as_mut_slice().ct_assign(src.0.as_slice(), choice);
    }
}
assign!(@derived [const P: i16, const S: i16] Numeric<P, S> where P);

impl CtAssign for Scaled96 {
    #[inline]
    fn ct_assign(&mut self, src: &Self, choice: Choice) {
        self.coefficient.ct_assign(&src.coefficient, choice);
        self.scale.ct_assign(&src.scale, choice);
    }
}
assign!(@derived [] Scaled96);

impl CtAssign for Scaled128 {
    #[inline]
    fn ct_assign(&mut self, src: &Self, choice: Choice) {
        let (mut coefficient, mut scale) = (self.coefficient(), self.scale());
        coefficient.ct_assign(&src.coefficient(), choice);
        scale.ct_assign(&src.scale(), choice);
        *self = Self::new(coefficient, scale);
    }
}
assign!(@derived [] Scaled128);

impl CtAssign for Scaled256 {
    #[inline]
    fn ct_assign(&mut self, src: &Self, choice: Choice) {
        let (mut coefficient, mut scale) = (self.raw(), self.scale());
        coefficient.ct_assign(&src.raw(), choice);
        scale.ct_assign(&src.scale(), choice);
        *self = Self::new(coefficient, scale);
    }
}
assign!(@derived [] Scaled256);

compare!([const S: i16] Fixed32<S>, |x: Self| (x.raw() as u32 ^ 1 << 31, 0u8));
compare!([const S: i16] Fixed64<S>, |x: Self| (x.raw() as u64 ^ 1 << 63, 0u8));
compare!([const S: i16] Fixed96<S>, |x: Self| (x.raw() as u128 ^ 1 << 127, 0u8));
compare!([const S: i16] Fixed128<S>, |x: Self| (x.raw() as u128 ^ 1 << 127, 0u8));
compare!([const S: i16] Fixed256<S>, |x: Self| wide_key(x.raw()));
compare!([const P: i16, const S: i16] Numeric<P, S> where P, |x: Self| wide_key(extend(x)));

/// These wrap a raw word, whose `==` also compares bits.
macro_rules! raw_eq {
    ($($t:ty, $words:expr);+) => {
        $(
            impl CtEq for $t {
                #[inline]
                fn ct_eq(&self, other: &Self) -> Choice {
                    $words(*self).ct_eq(&$words(*other))
                }
            }
            impl CtEqSlice for $t {}
        )+
    };
}

raw_eq!(
    Bits96, Bits96::to_le_bytes;
    Dpd<u32>, |x: Self| x.0;
    Dpd<u64>, |x: Self| x.0;
    Dpd<Bits96>, |x: Self| x.0;
    Dpd<u128>, |x: Self| x.0;
    Dpd<Bits256>, |x: Self| x.0.into_limbs()
);
