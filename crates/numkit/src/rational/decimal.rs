//! Long division that precedes the rounding to a decimal type.

use super::{Parts, Wide, extend, join, product_256, short, words};
use crate::{
    bounded::{
        POWERS, Value,
        compact::{POW10, compact_digits},
        digits,
    },
    limbs,
    traits::{inspect::zeros, integer::divide},
};

/// Quotient and remainder from one native division.
const fn native(n: u128, d: u128) -> (u128, u128) {
    let q = n / d;
    (q, n - q * d)
}

/// Divide r × 10^k by d, for r < d and k <= 38. The high half of the
/// product then stays below d.
#[expect(clippy::indexing_slicing, reason = "the caller bounds k")]
const fn compact(r: u128, k: i64, d: u128) -> (u128, u128) {
    let ten = POW10[k as usize];
    if let Some(n) = r.checked_mul(ten) {
        return native(n, d);
    }
    let z = limbs::divide(limbs::mul(words(r), words(ten)), words(d));
    (join(z.quotient), join(z.rem) >> z.shift)
}

/// Low four limbs, which hold every component.
const fn low(x: Wide) -> [u64; 4] {
    let [a, b, c, d, ..] = x.into_limbs();
    [a, b, c, d]
}

/// Widen four limbs.
const fn raise([a, b, c, d]: [u64; 4]) -> Wide {
    Wide::from_limbs([a, b, c, d, 0, 0, 0, 0])
}

/// Divide r × 10^k by d of up to 256 bits, for r < d and k <= 76.
#[expect(clippy::indexing_slicing, reason = "the caller bounds k")]
const fn wide(r: Wide, k: i64, d: Wide) -> (Wide, Wide) {
    let z = limbs::divide(limbs::mul(low(r), low(POWERS[k as usize])), low(d));
    (raise(z.quotient), raise(limbs::unshift(z.rem, z.shift)))
}

impl Parts {
    /// Quotient of components of up to 256 bits. Stop after the given number
    /// of decimal places, or once there are at least the given number of
    /// digits. The tail records a remainder. An exact quotient keeps the
    /// exponent closest to zero.
    pub(super) const fn quotient(self, places: i64, digits: i64) -> Value {
        if self.n.bit_len() == 0 {
            return Value::new(false, Wide::ZERO, 0);
        }
        let (m, e, tail) = if self.n.bit_len() <= 128 && self.d.bit_len() <= 128 {
            Self::compact_quotient(short(self.n), short(self.d), places, digits)
        } else {
            self.wide_quotient(places, digits)
        };
        let v = Value {
            m,
            e,
            neg: self.neg,
            tail,
        };
        if tail || e == 0 {
            return v;
        }
        let zeros = zeros(m) as i64;
        let shift = if zeros > -e { -e } else { zeros };
        Value::new(v.neg, v.cut(shift).0, e + shift)
    }

    /// Produce 38 digits at a time from native integers.
    const fn compact_quotient(n: u128, d: u128, places: i64, digits: i64) -> (Wide, i64, bool) {
        let mut left = shift(
            digits,
            compact_digits(n) as i64,
            compact_digits(d) as i64,
            places,
        );
        if left > 0 && left <= 38 {
            // Most quotients need only one native division.
            #[expect(clippy::indexing_slicing, reason = "checked above")]
            if let Some(n) = n.checked_mul(POW10[left as usize]) {
                let (q, r) = native(n, d);
                return (extend(q), -left, r != 0);
            }
        }
        let (q, mut r) = native(n, d);
        let (mut m, mut e) = (extend(q), 0);
        while left > 0 && r != 0 {
            let k = if left > 38 { 38 } else { left };
            let (q, rem) = compact(r, k, d);
            m = append(m, k, extend(q));
            r = rem;
            left -= k;
            e -= k;
        }
        (m, e, r != 0)
    }

    /// Produce 76 digits at a time from four limbs.
    const fn wide_quotient(self, places: i64, count: i64) -> (Wide, i64, bool) {
        let mut left = shift(count, digits(self.n), digits(self.d), places);
        let (mut m, mut r) = divide(self.n, self.d);
        let mut e = 0;
        while left > 0 && r.bit_len() != 0 {
            let k = if left > 76 { 76 } else { left };
            let (q, rem) = wide(r, k, self.d);
            m = append(m, k, q);
            r = rem;
            left -= k;
            e -= k;
        }
        (m, e, r.bit_len() != 0)
    }
}

/// A shift by k gives a quotient of k + n - d digits or one more, where n
/// and d are the lengths of the operands.
const fn shift(digits: i64, n: i64, d: i64, places: i64) -> i64 {
    let k = digits + d - n;
    if k > places { places } else { k }
}

/// Append k digits.
#[expect(clippy::indexing_slicing, reason = "k is at most 76")]
const fn append(m: Wide, k: i64, q: Wide) -> Wide {
    if m.bit_len() == 0 {
        q
    } else {
        product_256(m, POWERS[k as usize]).wrapping_add(q)
    }
}
