//! Order of exact magnitudes and of fixed-point representations.
use core::cmp::Ordering;

use crate::{
    Compact64, DotNetDecimal, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96,
    Scaled128, Scaled256,
    bounded::{Value, greater, scale_256},
};

/// Numeric order for two exact magnitudes.
pub(crate) const fn magnitude(mut x: Value, mut y: Value) -> Ordering {
    if x.e != y.e && !x.exact_zero() && !y.exact_zero() {
        let (a, b) = (x.adjusted(), y.adjusted());
        if a < b {
            return Ordering::Less;
        }
        if a > b {
            return Ordering::Greater;
        }
        // Equal leading positions bound the expansion by the longer input.
        if x.e > y.e {
            x.m = scale_256(x.m, (x.e - y.e) as u32);
        } else {
            y.m = scale_256(y.m, (y.e - x.e) as u32);
        }
    }
    if greater(x.m, y.m) {
        Ordering::Greater
    } else if greater(y.m, x.m) {
        Ordering::Less
    } else {
        Ordering::Equal
    }
}

/// Order by sign, magnitude and then quantum. Signed zeros differ.
#[inline]
const fn compare(x: Value, y: Value) -> Ordering {
    if x.neg != y.neg {
        return if x.neg {
            Ordering::Less
        } else {
            Ordering::Greater
        };
    }
    let c = match magnitude(x, y) {
        Ordering::Equal if x.e < y.e => Ordering::Less,
        Ordering::Equal if x.e > y.e => Ordering::Greater,
        other => other,
    };
    if x.neg { c.reverse() } else { c }
}

/// Fixed-point magnitudes can be compared directly even for signed minima.
macro_rules! fixed {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Order representations, distinguishing signs and quantum.
            pub const fn total_cmp(&self,b:&Self) -> Ordering {
                compare(fixed!(@value $kind,self), fixed!(@value $kind,b))
            }
            /// Order representations ignoring their signs.
            pub const fn total_cmp_abs(&self,b:&Self) -> Ordering {
                let mut x = fixed!(@value $kind,self);
                let mut y = fixed!(@value $kind,b);
                x.neg = false;
                y.neg = false;
                compare(x, y)
            }
        }
    };
    (@value compact,$x:ident) => { $x.fields().wide() };
    (@value wide,$x:ident) => { $x.fields() };
}
fixed!(Fixed32<S>, compact);
fixed!(Fixed64<S>, compact);
fixed!(Fixed96<S>, compact);
fixed!(Fixed128<S>, compact);
fixed!(Compact64, compact);
fixed!(Scaled96, compact);
fixed!(Scaled128, compact);
fixed!(DotNetDecimal, compact);
fixed!(Fixed256<S>, wide);
fixed!(Scaled256, wide);
fixed!(Numeric<P,S> where P, wide);
