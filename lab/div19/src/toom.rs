//! Toom-3 on unsigned coefficients at 0, 1, -1, 2 and infinity.
use crate::{
    BASE, Plan,
    fast::{less, update},
    split,
    wide::product,
};

/// Evaluate one operand. The point -1 returns its sign separately.
const fn eval<const POINT: i8>(dst: &mut [u64], x: &[u64], h: usize) -> bool {
    let (lo, rest) = x.split_at(h);
    let (mid, hi) = rest.split_at(h);
    let mut i = 0;
    let mut carry = 0;
    while i < h {
        let top = if i < hi.len() { hi[i] } else { 0 };
        let mut v = lo[i] as u128 + carry as u128;
        if POINT == 2 {
            v += 2 * mid[i] as u128 + 4 * top as u128;
        } else {
            v += top as u128;
            if POINT == 1 {
                v += mid[i] as u128;
            }
        }
        (carry, dst[i]) = split(v);
        i += 1;
    }
    dst[h] = carry;
    if POINT != -1 {
        return false;
    }
    let neg = carry == 0 && less(dst.split_at(h).0, mid);
    if neg {
        let mut borrow = false;
        i = 0;
        while i < h {
            let (d, c) = mid[i].overflowing_sub(dst[i] + borrow as u64);
            dst[i] = if c { d.wrapping_add(BASE) } else { d };
            borrow = c;
            i += 1;
        }
        debug_assert!(!borrow);
    } else {
        update::<true>(dst, mid);
    }
    neg
}

/// Subtract a small multiple, propagating the high product and borrow together.
const fn sub_scaled(a: &mut [u64], b: &[u64], factor: u64) {
    let mut carry = 0;
    let mut i = 0;
    while i < b.len() {
        let (hi, lo) = split(factor as u128 * b[i] as u128 + carry as u128);
        let (d, c) = a[i].overflowing_sub(lo);
        a[i] = if c { d.wrapping_add(BASE) } else { d };
        carry = hi + c as u64;
        i += 1;
    }
    if carry != 0 {
        debug_assert!(i < a.len());
        let under = update::<true>(a.split_at_mut(i).1, &[carry]);
        debug_assert!(!under);
    }
}

/// Exact division in the interpolation. The remainder is at most two.
const fn exact<const D: u64>(a: &mut [u64]) {
    let mut r = 0u64;
    let mut i = a.len();
    while i != 0 {
        i -= 1;
        let t = a[i] % D + r * (BASE % D);
        a[i] = a[i] / D + r * (BASE / D) + t / D;
        r = t % D;
    }
    debug_assert!(r == 0);
}

pub(super) const fn multiply(z: &mut [u64], a: &[u64], b: &[u64], s: &mut [u64], p: Plan) {
    let h = a.len().div_ceil(3);
    let e = h + 1;
    let (odd, s) = s.split_at_mut(2 * e);
    let (even, s) = s.split_at_mut(2 * e);
    let (two, s) = s.split_at_mut(2 * e);
    let (x, s) = s.split_at_mut(e);
    let (y, s) = s.split_at_mut(e);
    eval::<1>(x, a, h);
    eval::<1>(y, b, h);
    product(odd, x, y, s, p);
    let neg = eval::<-1>(x, a, h) ^ eval::<-1>(y, b, h);
    product(even, x, y, s, p);
    eval::<2>(x, a, h);
    eval::<2>(y, b, h);
    product(two, x, y, s, p);
    // even = (F(1)+F(-1))/2. For a negative evaluation form
    // F(1)-|F(-1)| by reverse subtraction in place.
    if neg {
        let mut i = 0;
        let mut borrow = false;
        while i < even.len() {
            let (d, c) = odd[i].overflowing_sub(even[i] + borrow as u64);
            even[i] = if c { d.wrapping_add(BASE) } else { d };
            borrow = c;
            i += 1;
        }
        debug_assert!(!borrow);
    } else {
        update::<false>(even, odd);
    }
    exact::<2>(even);
    update::<true>(odd, even);

    let (lo, rest) = z.split_at_mut(2 * h);
    let (gap, hi) = rest.split_at_mut(2 * h);
    crate::fast::clear(gap);
    product(lo, a.split_at(h).0, b.split_at(h).0, s, p);
    product(hi, a.split_at(2 * h).1, b.split_at(2 * h).1, s, p);
    update::<true>(even, lo);
    update::<true>(even, hi);
    // (F(2)-c0-16c4)/2 - 2c2 - (c1+c3) = 3c3.
    update::<true>(two, lo);
    sub_scaled(two, hi, 16);
    exact::<2>(two);
    sub_scaled(two, even, 2);
    update::<true>(two, odd);
    exact::<3>(two);
    update::<true>(odd, two);
    update::<false>(z.split_at_mut(h).1, odd);
    update::<false>(z.split_at_mut(2 * h).1, even);
    // A short high block can leave less than 2e space for c3.
    let tail = z.split_at_mut(3 * h).1;
    let used = crate::len(two);
    update::<false>(tail, two.split_at(used).0);
}
