//! Bounded Karatsuba products for promoted components of similar size.
//! At most three splits, with eight-word product and square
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
pub(super) fn pack<const N: usize>(a: &[u64; N]) -> BigUint {
    let pairs = a.map(|x| [x as u32, (x >> 32) as u32]);
    BigUint::from_slice(pairs.as_flattened())
}

/// Zero-extend the magnitude into an already sized block.
pub(super) fn words<const N: usize>(a: &BigUint) -> [u64; N] {
    debug_assert!(a.bits() <= 64 * N as u64);
    let mut out = [0u64; N];
    for (v, u) in out.iter_mut().zip(a.iter_u64_digits()) {
        *v = u;
    }
    out
}

/// Add a complete product row or the part above a square's diagonal.
/// First add all the low halves, then the high halves one word to the
/// left. Each pass has one carry chain. The new top word starts empty
/// and the previous row and the multiplicand each fit in N-START
/// words. Adding their scaled values fits in N-START+1 words.
#[inline(always)]
#[expect(clippy::indexing_slicing, reason = "I,j < N and M = 2*N")]
const fn accumulate<const I: usize, const START: usize, const N: usize, const M: usize>(
    x: &[u64; N],
    y: u64,
    out: &mut [u64; M],
) {
    const {
        assert!(I < N && START < N && M == 2 * N);
    }
    let mut high = [0u64; N];
    let mut carry = false;
    let mut j = START;
    while j < N {
        let p = x[j] as u128 * y as u128;
        high[j] = (p >> 64) as u64;
        (out[I + j], carry) = adc(out[I + j], p as u64, carry);
        j += 1;
    }
    out[I + N] = carry as u64;
    carry = false;
    j = START;
    while j < N {
        (out[I + j + 1], carry) = adc(out[I + j + 1], high[j], carry);
        j += 1;
    }
    debug_assert!(!carry);
}

/// A pair of word additions can overflow at most once.
#[inline(always)]
const fn adc(a: u64, b: u64, carry: bool) -> (u64, bool) {
    let (u, c0) = a.overflowing_add(b);
    let (v, c1) = u.overflowing_add(carry as u64);
    (v, c0 | c1)
}

/// Rotate eight rows through one accumulator, writing the new top word
/// directly because it lies beyond the previous row.
#[inline(never)]
const fn leaf(x: &[u64; 8], y: &[u64; 8]) -> [u64; 16] {
    let mut out = [0; 16];
    macro_rules! rows {
        ($($i:literal),+) => {
            $(accumulate::<$i,0,8,16>(x, y[$i], &mut out);)+
        };
    }
    rows!(0, 1, 2, 3, 4, 5, 6, 7);
    out
}

/// Save 64 word products at the 16-word level.
#[inline(never)]
pub(super) fn base(x: &[u64; 16], y: &[u64; 16]) -> [u64; 32] {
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
    // Subtraction adds the complement and a carry-in of one.
    // In that case the outgoing carry means there was no borrow.
    let mut c = sub;
    let mask = 0u64.wrapping_sub(sub as u64);
    let mut i = 0;
    while i < N {
        (out[i], c) = adc(a[i], b[i] ^ mask, c);
        i += 1;
    }
    (out, c != sub)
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

/// Accumulate one triangle in the same eight-word rows as multiplication.
/// Doubling it cannot overflow because the diagonal is nonnegative and
/// the whole square fits 16 words. Both passes use a single carry bit.
#[inline(never)]
#[expect(clippy::indexing_slicing, reason = "i < 8 and 2*i+1 < 16")]
const fn square8(x: &[u64; 8]) -> [u64; 16] {
    let mut t = [0; 16];
    macro_rules! rows {
        ($($i:literal),+) => {
            $(accumulate::<$i,{$i+1},8,16>(x,x[$i],&mut t);)+
        };
    }
    rows!(0, 1, 2, 3, 4, 5, 6);
    let mut carry = false;
    let mut i = 0;
    while i < 16 {
        (t[i], carry) = adc(t[i], t[i], carry);
        i += 1;
    }
    debug_assert!(!carry);
    i = 0;
    while i < 8 {
        let d = x[i] as u128 * x[i] as u128;
        (t[2 * i], carry) = adc(t[2 * i], d as u64, carry);
        (t[2 * i + 1], carry) = adc(t[2 * i + 1], (d >> 64) as u64, carry);
        i += 1;
    }
    debug_assert!(!carry);
    t
}

/// Three 36-product squares replace one 136-product triangle.
#[inline(never)]
pub(super) fn square16(x: &[u64; 16]) -> [u64; 32] {
    split::<true, 8, 16, 32>(x, x, |z, _| square8(z))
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
    fn square_leaf_carry_chains() {
        use super::{pack, square8, square16};
        for mask in 0u16..256 {
            let a = core::array::from_fn(|i| if mask & (1 << i) == 0 { 0 } else { u64::MAX });
            let b = a.map(|v| !v);
            let mut x = [0; 16];
            x.copy_from_slice([a, b].as_flattened());
            assert_eq!(pack(&square8(&a)), pack(&a) * pack(&a));
            assert_eq!(pack(&square16(&x)), pack(&x) * pack(&x));
        }
    }

    #[test]
    fn row_top_word_and_shifted_carries() {
        use super::{accumulate, pack};
        for y in [0, 1, 1 << 63, u64::MAX - 1, u64::MAX] {
            for x in [[u64::MAX; 8], [1; 8], [y; 8], [0; 8]] {
                let mut t = core::array::from_fn(|i| if i < 11 { u64::MAX } else { 0 });
                let expected = pack(&t) + ((pack(&x) * y) << 192usize);
                accumulate::<3, 0, 8, 16>(&x, y, &mut t);
                assert_eq!(pack(&t), expected);

                let mut t = core::array::from_fn(|i| if i < 11 { u64::MAX } else { 0 });
                let tail = (pack(&x) >> 256usize) << 256usize;
                let expected = pack(&t) + ((tail * y) << 192usize);
                accumulate::<3, 4, 8, 16>(&x, y, &mut t);
                assert_eq!(pack(&t), expected);
            }
        }
    }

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
