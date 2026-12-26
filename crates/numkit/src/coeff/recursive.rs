// Compiled separately inside radix and wide, without indirect calls.
use super::{KAR, clear, divide_digit, len, less, product, school, split, sub, update};

/// |lo-hi| in a single pass after comparison. The high half may be one shorter.
pub(super) const fn difference(dst: &mut [u64], lo: &[u64], hi: &[u64]) -> bool {
    let n = lo.len();
    let m = hi.len();
    let neg = (n == m || lo[n - 1] == 0) && less(lo.split_at(m).0, hi);
    let mut borrow = false;
    let mut i = 0;
    while i < m {
        let (x, y) = if neg { (hi[i], lo[i]) } else { (lo[i], hi[i]) };
        let (z, c) = sub(x, y, borrow);
        dst[i] = z;
        borrow = c;
        i += 1;
    }
    if n > m {
        dst[m] = lo[m] - borrow as u64;
    }
    neg
}

/// Difference-form Karatsuba. Low and high products go straight into output.
pub(super) const fn kar(z: &mut [u64], a: &[u64], b: &[u64], s: &mut [u64]) {
    let n = a.len();
    if n < KAR {
        school(z, a, b);
        return;
    }
    let h = n.div_ceil(2);
    let (a0, a1) = a.split_at(h);
    let (b0, b1) = b.split_at(h);
    let (z0, z1) = z.split_at_mut(2 * h);
    kar(z0, a0, b0, s);
    kar(z1, a1, b1, s);
    let (mid, s) = s.split_at_mut(2 * h + 1);
    let (d, s) = s.split_at_mut(2 * h + 1);
    let (da, db) = mid.split_at_mut(2 * h).0.split_at_mut(h);
    let neg = difference(da, a0, a1) ^ difference(db, b0, b1);
    kar(d.split_at_mut(2 * h).0, da, db, s);
    combine(z,mid,d,h,neg);
}

/// Recompose the middle term from the two outer products and the
/// signed product of differences. A square always has a positive sign.
#[inline]
pub(super) const fn combine(z:&mut [u64],mid:&mut [u64],d:&mut [u64],h:usize,neg:bool) {
    let (z0,z1) = z.split_at(2*h);
    d[2 * h] = 0;
    mid.split_at_mut(2 * h).0.copy_from_slice(z0);
    mid[2 * h] = 0;
    update::<false>(mid, z1);
    if neg {
        update::<false>(mid, d);
    } else {
        update::<true>(mid, d);
    }
    update::<false>(z.split_at_mut(h).1, mid);
}

/// Evaluate one operand. The point -1 returns its sign separately.
pub(super) const fn eval<const POINT: i8>(dst: &mut [u64], x: &[u64], h: usize) -> bool {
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
            let (d, c) = sub(mid[i], dst[i], borrow);
            dst[i] = d;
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
        let (d, c) = sub(a[i], lo, false);
        a[i] = d;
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
        (a[i], r) = divide_digit::<D>(r, a[i]);
    }
    debug_assert!(r == 0);
}

/// Toom-3 at 0, 1, -1, 2 and infinity. All five products reuse the
/// scratch after the three 2e-word results and two e-word evaluations.
pub(super) const fn toom(z: &mut [u64], a: &[u64], b: &[u64], s: &mut [u64]) {
    let h = a.len().div_ceil(3);
    let e = h + 1;
    let (odd, s) = s.split_at_mut(2 * e);
    let (even, s) = s.split_at_mut(2 * e);
    let (two, s) = s.split_at_mut(2 * e);
    let (x, s) = s.split_at_mut(e);
    let (y, s) = s.split_at_mut(e);
    eval::<1>(x, a, h);
    eval::<1>(y, b, h);
    product(odd, x, y, s);
    let neg = eval::<-1>(x, a, h) ^ eval::<-1>(y, b, h);
    product(even, x, y, s);
    eval::<2>(x, a, h);
    eval::<2>(y, b, h);
    product(two, x, y, s);
    let (lo, rest) = z.split_at_mut(2 * h);
    let hi = rest.split_at_mut(2 * h).1;
    product(lo, a.split_at(h).0, b.split_at(h).0, s);
    product(hi, a.split_at(2 * h).1, b.split_at(2 * h).1, s);
    interpolate(z,h,odd,even,two,neg);
}

/// Exact interpolation shared by products and squares. The output
/// already holds the values at zero and infinity at the two ends.
#[inline]
pub(super) const fn interpolate(z:&mut [u64],h:usize,odd:&mut [u64],even:&mut [u64],two:&mut [u64],neg:bool) {
    // even = (F(1)+F(-1))/2. For a negative evaluation form
    // F(1)-|F(-1)| by reverse subtraction in place.
    if neg {
        let mut i = 0;
        let mut borrow = false;
        while i < even.len() {
            let (d, c) = sub(odd[i], even[i], borrow);
            even[i] = d;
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
    clear(gap);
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
    let used = len(two);
    update::<false>(tail, two.split_at(used).0);
}

/// Add digit * x to the running product. The spill beyond x fits one limb.
const fn row(out: &mut [u64], x: &[u64], digit: u64) {
    if digit == 0 {
        return;
    }
    let mut carry = 0;
    let mut i = 0;
    while i < x.len() {
        (carry, out[i]) = split(x[i] as u128 * digit as u128 + out[i] as u128 + carry as u128);
        i += 1;
    }
    if carry != 0 {
        let overflow = update::<false>(out.split_at_mut(i).1, &[carry]);
        debug_assert!(!overflow);
    }
}

/// Product of two numbers with small overhangs. Keeping the main product at
/// width n avoids doubling the NTT length at a power-of-two boundary.
pub(super) const fn extended(out: &mut [u64], x: &[u64], y: &[u64], n: usize, s: &mut [u64]) {
    let (lo, hi) = out.split_at_mut(2 * n);
    let a = x.split_at(n).0;
    product(lo, a, y.split_at(n).0, s);
    clear(hi);
    let mut i = n;
    while i < y.len() {
        row(out.split_at_mut(i).1, a, y[i]);
        i += 1;
    }
    i = n;
    while i < x.len() {
        row(out.split_at_mut(i).1, y, x[i]);
        i += 1;
    }
}

/// Force both signs at -1, the zero difference and truncated high thirds.
/// Compare the two recursive schedules to an independent binary integer.
#[test]
fn signed_splits() {
    use alloc::vec;
    use num_bigint::BigUint;

    let mut digit = [0];
    assert!(update::<true>(&mut digit, &[1]));
    let max = digit[0];
    let base = BigUint::from(max) + 1u8;
    let value = |x: &[u64]| x.iter().rev().fold(BigUint::ZERO, |a, &b| a * &base + b);
    for n in [
        KAR,
        KAR + 1,
        2 * KAR - 1,
        super::TOOM,
        super::TOOM + 1,
        super::TOOM + 2,
    ] {
        let h = n.div_ceil(3);
        let mut negative = vec![0; n];
        negative[h..2 * h].fill(max);
        negative[n - 1] = 1;
        let positive = vec![max; n];
        let mut zero = vec![0; n];
        zero[..2 * h].fill(max);
        for (a, b) in [
            (&negative, &positive),
            (&positive, &negative),
            (&negative, &negative),
            (&zero, &positive),
            (&positive, &positive),
        ] {
            let expected = value(a) * value(b);
            let mut z = vec![max; 2 * n];
            let mut s = vec![max; 8 * n + 2];
            kar(&mut z, a, b, &mut s[1..=6 * n]);
            assert_eq!(value(&z), expected);
            assert_eq!(s[6 * n + 1], max);
            s.fill(max);
            z.fill(max);
            toom(&mut z, a, b, &mut s[1..=8 * n]);
            assert_eq!(value(&z), expected);
            assert_eq!((s[0], s[8 * n + 1]), (max, max));
        }
    }
}
