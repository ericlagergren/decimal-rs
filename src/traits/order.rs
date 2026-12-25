//! Representation order and the non-NaN comparison used by nextToward.
use core::cmp::Ordering;

use crate::{
    Compact64, DotNetDecimal, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Kind, Numeric,
    Scaled96, Scaled128, Scaled256,
    bounded::{Value, greater, scale_256},
};

/// Positive representations in ascending order. Negative order is reversed.
const fn rank(kind: Kind) -> u8 {
    match kind {
        Kind::Finite => 0,
        Kind::Infinite => 1,
        Kind::Signaling => 2,
        Kind::Quiet => 3,
    }
}

/// Numeric order for two exact magnitudes, also used for diagnostic payloads.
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

/// Numerical order collapses signed zeros and ignores quantum. The caller
/// propagates NaNs first in this mode. Total order includes both distinctions.
#[inline]
pub(crate) const fn compare(x: Value, k: Kind, y: Value, l: Kind, total: bool) -> Ordering {
    let (a, b) = (rank(k), rank(l));
    if !total && a == 0 && b == 0 && x.exact_zero() && y.exact_zero() {
        return Ordering::Equal;
    }
    if x.neg != y.neg {
        return if x.neg {
            Ordering::Less
        } else {
            Ordering::Greater
        };
    }
    let c = if a < b {
        Ordering::Less
    } else if a > b {
        Ordering::Greater
    } else {
        match magnitude(x, y) {
            Ordering::Equal if total && x.e < y.e => Ordering::Less,
            Ordering::Equal if total && x.e > y.e => Ordering::Greater,
            other => other,
        }
    };
    if x.neg { c.reverse() } else { c }
}

/// Fixed-point magnitudes can be compared directly even for signed minima.
macro_rules! fixed {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Order representations, distinguishing signs and quantum.
            pub const fn total_cmp(&self,b:&Self) -> Ordering {
                compare(fixed!(@value $kind,self),Kind::Finite,fixed!(@value $kind,b),Kind::Finite,true)
            }
            /// Order representations ignoring their signs.
            pub const fn total_cmp_abs(&self,b:&Self) -> Ordering {
                let mut x = fixed!(@value $kind,self);
                let mut y = fixed!(@value $kind,b);
                x.neg = false;
                y.neg = false;
                compare(x,Kind::Finite,y,Kind::Finite,true)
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
