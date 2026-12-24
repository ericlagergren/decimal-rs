//! Bounded Karatsuba products for promoted components of similar size.
//! At most three splits, with eight-word product and 16-word square
//! leaves. All intermediate blocks stay on the stack.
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
/// Avoid allocating a temporary `Vec<u32>` for each product on 64-bit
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

/// On ARM, form each partial product independently of the carry.
/// Only the final low-word addition waits on the preceding limb.
#[inline(always)]
const fn mac(x: u64, y: u64, z: u64, c: u64) -> (u64, u64) {
    let p = x as u128 * y as u128 + z as u128;
    if cfg!(target_arch = "aarch64") {
        let (v, k) = (p as u64).overflowing_add(c);
        (v, ((p >> 64) as u64).wrapping_add(k as u64))
    } else {
        let t = p + c as u128;
        (t as u64, (t >> 64) as u64)
    }
}

/// One row of the eight-word product. All row lengths and offsets
/// are constants, so the accumulator stays in registers where possible.
#[inline(always)]
#[expect(clippy::indexing_slicing, reason = "I,j < 8 and I+8 < 16")]
const fn add_row<const I: usize>(x: &[u64; 8], y: u64, out: &mut [u64; 16]) {
    const {
        assert!(I < 8);
    }
    let mut c = 0u64;
    let mut j = 0;
    while j < 8 {
        (out[I + j], c) = mac(x[j], y, out[I + j], c);
        j += 1;
    }
    out[I + 8] = c;
}

/// Rotate eight rows through one accumulator, writing the new top word
/// directly because it lies beyond the previous row.
#[inline(never)]
const fn leaf(x: &[u64; 8], y: &[u64; 8]) -> [u64; 16] {
    let mut out = [0; 16];
    macro_rules! rows {
        ($($i:literal),+) => {
            $(add_row::<$i>(x, y[$i], &mut out);)+
        };
    }
    rows!(0, 1, 2, 3, 4, 5, 6, 7);
    out
}

/// Save 64 word products at the 16-word level. Squares already
/// omit the second triangle, so keep their existing cutoff.
#[inline(never)]
fn base(x: &[u64; 16], y: &[u64; 16]) -> [u64; 32] {
    split::<false, 8, 16, 32>(x, y, leaf)
}

/// Expose the carry chain to LLVM. These are baseline ADC and SBB,
/// without a target-feature requirement or runtime CPU test.
#[cfg(target_arch = "x86_64")]
#[expect(clippy::indexing_slicing, reason = "all three arrays have N words")]
fn combine<const N: usize>(a: &[u64; N], b: &[u64; N], sub: bool) -> ([u64; N], bool) {
    use core::arch::x86_64::{_addcarry_u64, _subborrow_u64};
    let mut out = [0u64; N];
    let mut c = 0u8;
    let mut i = 0;
    while i < N {
        c = if sub {
            _subborrow_u64(c, a[i], b[i], &mut out[i])
        } else {
            _addcarry_u64(c, a[i], b[i], &mut out[i])
        };
        i += 1;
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
    reason = "L = 2*N, M = 2*L for every instantiation"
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
        // Compare the top words first. Equal prefixes require a full comparison.
        let neg = if a[N - 1] != b[N - 1] {
            a[N - 1] < b[N - 1]
        } else {
            a.iter().rev().cmp(b.iter().rev()).is_lt()
        };
        let (larger, smaller) = if neg { (b, a) } else { (a, b) };
        (combine(larger, smaller, true).0, neg)
    };
    let (dx, sx) = difference(&x[0], &x[1]);
    // With equal operands the signed correction is always -dx².
    let (t, sub) = if SQUARE {
        (mul(&dx, &dx), true)
    } else {
        let (dy, sy) = difference(&y[1], &y[0]);
        (mul(&dx, &dy), sx != sy)
    };
    // In base B=2^(64*N), both middle digits need lo[1]+hi[0].
    // Compute this overlap once. The signed correction is split into
    // independent halves before propagating the two short carries.
    let lo = lo.as_chunks::<N>().0;
    let hi = hi.as_chunks::<N>().0;
    let t = t.as_chunks::<N>().0;
    let (overlap, c) = combine(&lo[1], &hi[0], false);
    let middle = |block: &[u64; N], correction: &[u64; N]| {
        let (sum, carry) = combine(&overlap, block, false);
        let (digit, adjust) = combine(&sum, correction, sub);
        let high = i64::from(c) + i64::from(carry);
        (
            digit,
            if sub {
                high - i64::from(adjust)
            } else {
                high + i64::from(adjust)
            },
        )
    };
    let (low_digit, mut extra) = middle(&lo[0], &t[0]);
    let (mut high_digit, top) = middle(&hi[1], &t[1]);
    // A subtractive low correction can borrow one unit. The complete
    // middle coefficient is nonnegative, so its final carry cannot.
    for digit in &mut high_digit {
        let sum = *digit as i128 + extra as i128;
        *digit = sum as u64;
        extra = (sum >> 64) as i64;
        if extra == 0 {
            break;
        }
    }
    debug_assert!(top + extra >= 0);
    let mut carry = (top + extra) as u64;
    let mut out = [0; M];
    let blocks = out.as_chunks_mut::<N>().0;
    blocks[0] = lo[0];
    blocks[1] = low_digit;
    blocks[2] = high_digit;
    blocks[3] = hi[1];
    for digit in &mut blocks[3] {
        let (v, k) = digit.overflowing_add(carry);
        *digit = v;
        carry = k as u64;
        if !k {
            break;
        }
    }
    debug_assert_eq!(carry, 0);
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
        (t[I + j], c) = mac(x[j], x[I], t[I + j], c);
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

/// Two splits for two 32-word factors.
fn medium(x: &[u64; 32], y: &[u64; 32]) -> [u64; 64] {
    split::<false, 16, 32, 64>(x, y, base)
}

/// Three splits for two 64-word factors.
fn large(x: &[u64; 64], y: &[u64; 64]) -> [u64; 128] {
    split::<false, 32, 64, 128>(x, y, medium)
}

#[cfg(test)]
mod tests {
    use super::{BigUint, Coeff, multiply};

    #[test]
    fn equal_prefixes_and_leaf_carries() {
        use super::{base, leaf, pack};
        for i in 0..8 {
            for digit in [0, 1, 1 << 63, u64::MAX - 1, u64::MAX] {
                let a = core::array::from_fn(|j| if j == i { digit } else { u64::MAX });
                let b = core::array::from_fn(|j| if j == 7 - i { !digit } else { u64::MAX });
                assert_eq!(pack(&leaf(&a, &b)), pack(&a) * pack(&b));
                let x = core::array::from_fn(|j| if j == i { digit } else { u64::MAX });
                let mut y = x;
                y.rotate_left(8);
                for (l, r) in [(&x, &x), (&x, &y), (&y, &x), (&y, &y)] {
                    assert_eq!(pack(&base(l, r)), pack(l) * pack(r));
                }
            }
        }
    }

    #[test]
    fn overlap_carries_and_borrows() {
        use super::{large, pack};
        for mask in 0u32..256 {
            // Four quarters per factor, each entirely zero or maximal.
            let a = core::array::from_fn::<_, 64, _>(|i| {
                if mask & (1 << (i / 16)) != 0 {
                    u64::MAX
                } else {
                    0
                }
            });
            let b = core::array::from_fn::<_, 64, _>(|i| {
                if mask & (16 << (i / 16)) != 0 {
                    u64::MAX
                } else {
                    0
                }
            });
            assert_eq!(pack(&large(&a, &b)), pack(&a) * pack(&b));
        }
    }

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
        for len in [16usize, 32, 64] {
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
