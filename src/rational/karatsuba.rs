//! Bounded Karatsuba products for promoted components of similar size.
//! The 16-word base case keeps the inner loop length visible to LLVM.
//! One or two levels need no intermediate BigUint allocations.
use super::magnitude::Coeff;
use crate::BigUint;

/// Only pad nearly full blocks. Keep skewed and larger products on
/// the general path, including its unbounded recursion.
pub(super) fn multiply(a: &Coeff, b: &Coeff) -> Coeff {
    if let (Coeff::Large(x), Coeff::Large(y)) = (a, b) {
        // BigUint trims whole low zero words before multiplication.
        if x.trailing_zeros().unwrap_or(0) >= 64 || y.trailing_zeros().unwrap_or(0) >= 64 {
            return a.mul(b);
        }
        let result = match (x.bits(), y.bits()) {
            (961..=1024, 961..=1024) => pack(&base(&words(x), &words(y))),
            (1857..=2048, 1857..=2048) => pack(&medium(&words(x), &words(y))),
            (3713..=4096, 3713..=4096) => pack(&large(&words(x), &words(y))),
            _ => return a.mul(b),
        };
        return Coeff::Large(result);
    }
    a.mul(b)
}

/// Feed the portable constructor a bounded array of digit pairs.
/// Avoid allocating a temporary Vec<u32> for each product on 64-bit
/// systems, where BigUint copies pairs into a new native buffer.
fn pack<const N: usize>(a: &[u64; N]) -> BigUint {
    let pairs = a.map(|x| [x as u32, (x >> 32) as u32]);
    BigUint::from_slice(pairs.as_flattened())
}

/// Zero-extend the magnitude into an already sized block.
fn words<const N: usize>(a: &BigUint) -> [u64; N] {
    debug_assert!(a.bits() <= 64 * N as u64);
    let mut out = [0u64; N];
    for (v, u) in out.iter_mut().zip(a.iter_u64_digits()) {
        *v = u;
    }
    out
}

/// A row ends one word beyond the previous row, so its carry is a store.
#[expect(clippy::indexing_slicing, reason = "i,j < 16 and i+16 < 32")]
const fn base(x: &[u64; 16], y: &[u64; 16]) -> [u64; 32] {
    let mut out = [0; 32];
    let mut i = 0;
    while i < 16 {
        let mut c = 0u64;
        let mut j = 0;
        while j < 16 {
            let p = x[j] as u128 * y[i] as u128 + out[i + j] as u128 + c as u128;
            out[i + j] = p as u64;
            c = (p >> 64) as u64;
            j += 1;
        }
        out[i + 16] = c;
        i += 1;
    }
    out
}

/// Expose the carry chain to LLVM. These are baseline ADC and SBB,
/// without a target-feature requirement or runtime CPU test.
#[cfg(target_arch = "x86_64")]
#[expect(clippy::indexing_slicing, reason = "all three arrays have N words")]
fn combine<const N: usize>(a: &[u64; N], b: &[u64; N], sub: bool) -> ([u64; N], bool) {
    use core::arch::x86_64::{_addcarry_u64, _subborrow_u64};
    let mut out = [0u64; N];
    const {
        assert!(N.is_multiple_of(8));
    }
    let mut c = 0u8;
    let mut i = 0;
    while i < N {
        // Bound each chain so the loop never needs a partial tail.
        let mut j = 0;
        while j < 8 {
            let k = i + j;
            c = if sub {
                _subborrow_u64(c, a[k], b[k], &mut out[k])
            } else {
                _addcarry_u64(c, a[k], b[k], &mut out[k])
            };
            j += 1;
        }
        i += 8;
    }
    (out, c != 0)
}

#[cfg(not(target_arch = "x86_64"))]
use portable as combine;

/// Return the low words and a carry (or borrow).
#[cfg(any(not(target_arch = "x86_64"), test))]
#[expect(clippy::indexing_slicing, reason = "all three arrays have N words")]
const fn portable<const N: usize>(a: &[u64; N], b: &[u64; N], sub: bool) -> ([u64; N], bool) {
    let mut out = [0u64; N];
    let mut c = false;
    let mut i = 0;
    while i < N {
        (out[i], c) = if sub {
            let (t, c0) = a[i].overflowing_sub(b[i]);
            let (v, c1) = t.overflowing_sub(c as u64);
            (v, c0 | c1)
        } else {
            let (t, c0) = a[i].overflowing_add(b[i]);
            let (v, c1) = t.overflowing_add(c as u64);
            (v, c0 | c1)
        };
        i += 1;
    }
    (out, c)
}

/// With B = 2^(64*N), the middle coefficient is
/// lo + hi + (x0-x1)*(y1-y0) = x0*y1 + x1*y0 < 2*B^2.
/// It is nonnegative, so subtraction can only borrow from a set carry.
/// The final product fits M words, including the last propagation.
#[expect(
    clippy::indexing_slicing,
    reason = "L = 2*N, M = 2*L for both instantiations"
)]
#[inline]
fn split<const SQUARE: bool, const N: usize, const L: usize, const M: usize>(
    x: &[u64; L],
    y: &[u64; L],
    mul: impl Fn(&[u64; N], &[u64; N]) -> [u64; L],
) -> [u64; M] {
    const {
        assert!(L == 2 * N && M == 2 * L && N > 0);
    }
    let (x, y) = (x.as_chunks::<N>().0, y.as_chunks::<N>().0);
    let lo = mul(&x[0], &y[0]);
    let hi = mul(&x[1], &y[1]);
    // Subtractive Karatsuba keeps both differences within the half width.
    let difference = |a: &[u64; N], b: &[u64; N]| {
        let (v, neg) = combine(a, b, true);
        if neg {
            (combine(b, a, true).0, true)
        } else {
            (v, false)
        }
    };
    let (dx, sx) = difference(&x[0], &x[1]);
    // With equal operands the signed correction is always -dx².
    let (t, sub) = if SQUARE {
        (mul(&dx, &dx), true)
    } else {
        let (dy, sy) = difference(&y[1], &y[0]);
        (mul(&dx, &dy), sx != sy)
    };
    let mut out = [0u64; M];
    out[..L].copy_from_slice(&lo);
    out[L..].copy_from_slice(&hi);
    let (sum, top) = combine(&lo, &hi, false);
    let (middle, adjust) = combine(&sum, &t, sub);
    debug_assert!(!adjust || top == sub);
    let mut carry = false;
    let mut i = 0;
    while i < L {
        (out[N + i], carry) = out[N + i].carrying_add(middle[i], carry);
        i += 1;
    }
    let mut extra = (top ^ adjust) as u64 + carry as u64;
    for v in &mut out[N + L..] {
        let (z, c) = v.overflowing_add(extra);
        *v = z;
        extra = c as u64;
        if !c {
            break;
        }
    }
    debug_assert_eq!(extra, 0);
    out
}

/// One off-diagonal row of a triangular 16-word square. The row
/// stops one word beyond its predecessor, so the carry is a store.
#[inline(always)]
#[expect(clippy::indexing_slicing, reason = "I < j < 16 and I+16 < 32")]
const fn row<const I: usize>(x: &[u64; 16], t: &mut [u64; 32]) {
    const {
        assert!(I < 15);
    }
    let mut c = 0u64;
    let mut j = I + 1;
    while j < 16 {
        let p = x[j] as u128 * x[I] as u128 + t[I + j] as u128 + c as u128;
        t[I + j] = p as u64;
        c = (p >> 64) as u64;
        j += 1;
    }
    t[I + 16] = c;
}

/// Double one two-word block of the triangle and add its diagonal.
/// The incoming carry is at most two. Even (2^64-1)^2 + 2 fits u128.
#[inline(always)]
#[expect(clippy::indexing_slicing, reason = "I < 16 and 2*I+1 < 32")]
const fn diagonal<const I: usize>(x: &[u64; 16], t: &mut [u64; 32], carry: u64) -> u64 {
    const {
        assert!(I < 16);
    }
    let d = x[I] as u128 * x[I] as u128 + carry as u128;
    let pair = (t[2 * I + 1] as u128) << 64 | t[2 * I] as u128;
    let (sum, k) = (pair << 1).overflowing_add(d);
    t[2 * I] = sum as u64;
    t[2 * I + 1] = (sum >> 64) as u64;
    (pair >> 127) as u64 + k as u64
}

/// Expose fixed row lengths to the optimizer without unrolling the
/// outer levels. Only one copy of each off-diagonal product is needed.
#[inline(never)]
const fn square16(x: &[u64; 16]) -> [u64; 32] {
    let mut t = [0; 32];
    let mut carry = 0;
    macro_rules! rows {
        ($($i:literal),+) => {
            $(row::<$i>(x,&mut t);)+
            $(carry=diagonal::<$i>(x,&mut t,carry);)+
        };
    }
    rows!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14);
    carry = diagonal::<15>(x, &mut t, carry);
    debug_assert!(carry == 0);
    t
}

/// Split a square once, using just one half-width difference.
fn square32(x: &[u64; 32]) -> [u64; 64] {
    split::<true, 16, 32, 64>(x, x, |z, _| square16(z))
}

/// Use the smallest nearly full square block, with no intermediate
/// allocations. The caller handles other widths and repeated halves.
pub(super) fn square(x: &BigUint) -> Option<BigUint> {
    match x.bits() {
        961..=1024 => Some(pack(&square16(&words(x)))),
        1985..=2048 => Some(pack(&square32(&words(x)))),
        3841..=4096 => {
            let a = words(x);
            Some(pack(&split::<true, 32, 64, 128>(&a, &a, |z, _| {
                square32(z)
            })))
        }
        _ => None,
    }
}

/// One split for two 32-word factors.
fn medium(x: &[u64; 32], y: &[u64; 32]) -> [u64; 64] {
    split::<false, 16, 32, 64>(x, y, base)
}

/// Two splits for two 64-word factors.
fn large(x: &[u64; 64], y: &[u64; 64]) -> [u64; 128] {
    split::<false, 32, 64, 128>(x, y, medium)
}

#[cfg(test)]
mod tests {
    use super::{BigUint, Coeff, multiply};

    #[test]
    fn digit_pairs_and_base_products() {
        use super::{base, pack};
        for i in 0..16 {
            let x = core::array::from_fn::<_, 16, _>(|j| if j == i { 0 } else { u64::MAX });
            let y = core::array::from_fn::<_, 16, _>(|j| if j == i { u64::MAX } else { 0 });
            let a = BigUint::new(
                x.iter()
                    .flat_map(|v| [*v as u32, (*v >> 32) as u32])
                    .collect(),
            );
            let b = BigUint::from(u64::MAX) << (64 * i);
            assert_eq!(pack(&x), a);
            assert_eq!(pack(&base(&x, &y)), a * b);
        }
    }

    #[test]
    fn carry_and_borrow_chains() {
        use super::{combine, portable};
        for len in 0..=64 {
            let x = core::array::from_fn::<_, 64, _>(|i| if i < len { u64::MAX } else { 0 });
            let y = core::array::from_fn::<_, 64, _>(|i| if i == 0 { 1 } else { 0 });
            let (sum, c) = combine(&x, &y, false);
            assert_eq!(c, len == 64);
            assert_eq!((sum, c), portable(&x, &y, false));
            assert_eq!(combine(&sum, &y, true), (x, c));
            assert_eq!(combine(&x, &y, true), portable(&x, &y, true));
            assert_eq!(combine(&y, &x, true), portable(&y, &x, true));
        }
    }

    #[test]
    fn split_carries_and_signs() {
        let mut seed = 38125u64;
        let mut sample = |n| {
            BigUint::new(
                (0..n)
                    .map(|_| {
                        seed ^= seed << 13;
                        seed ^= seed >> 7;
                        seed ^= seed << 17;
                        seed as u32
                    })
                    .collect(),
            )
        };
        for len in [32usize, 64] {
            let half = BigUint::from(1u8) << (len * 32);
            let full = &half * &half;
            let values = [
                &full - 1u8,
                &full - &half + 1u8,
                &full - &half - 1u8,
                (&full >> 1usize) + &half - 1u8,
                &full - (&half >> 1usize) + 1u8,
            ];
            let check = |a: &BigUint, b: &BigUint| {
                assert_eq!(
                    multiply(&Coeff::from(a.clone()), &Coeff::from(b.clone())),
                    Coeff::from(a * b)
                );
            };
            for x in &values {
                for y in &values {
                    check(x, y);
                }
            }
            for _ in 0..512 {
                check(&sample(len * 2), &sample(len * 2));
            }
        }
    }
}
