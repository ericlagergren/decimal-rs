//! Exact decimal limb arithmetic. The slice kernels borrow the caller's scratch.
//! Only the adapters that construct arbitrary precision results need alloc.
#![expect(
    clippy::indexing_slicing,
    reason = "ranges are bounded by the operand, result and workspace widths"
)]
use alloc::{vec, vec::Vec};

use super::Coeff;

/// Bind the shared reciprocal algorithm to this radix at compile time.
mod inverse {
    include!("inverse.rs");
}
mod ntt;
mod owned;
pub(crate) use owned::Workspace;
mod square;
/// Bind Karatsuba and Toom to the local schoolbook kernel and digit operations.
mod recursive {
    include!("recursive.rs");
}
use recursive::{extended, kar};

use super::words::{clear, len, less};

/// First width where five evaluations beat Karatsuba.
const TOOM: usize = if cfg!(target_arch = "aarch64") {
    160
} else {
    320
};
/// Minimum width for a three-prime transform.
const NTT: usize = if cfg!(target_arch = "aarch64") {
    384
} else {
    448
};

/// Decimal radix. A product and two added digits fit in u128.
pub(super) const BASE: u64 = 10_000_000_000_000_000_000;
/// Widened radix.
const B: u128 = BASE as u128;
/// Karatsuba entry in equal-sized words.
const KAR: usize = if cfg!(target_arch = "x86_64") { 40 } else { 48 };
/// Recursive division entry in quotient words.
const RECURSIVE: usize = if cfg!(target_arch = "aarch64") {
    48
} else {
    32
};
/// Minimum quotient width for truncating the divisor.
const TRUNCATED: usize = if cfg!(target_arch = "aarch64") {
    32
} else {
    24
};

/// Add or subtract magnitudes, with a >= b for subtraction.
pub(super) fn sum<const SUB: bool>(a: &[u64], b: &[u64]) -> Coeff {
    let (a, b) = if a.len() >= b.len() { (a, b) } else { (b, a) };
    let mut result = Vec::with_capacity(a.len() + 1);
    result.extend_from_slice(a);
    if update::<SUB>(&mut result, b) {
        debug_assert!(!SUB);
        result.push(1);
    }
    Coeff::pack(result)
}

impl Coeff {
    /// Compute a × 10^places ± self when the scaled a has 39..=57 digits.
    /// Return the magnitude, sign reversal, digits removed and sticky bit.
    pub(crate) fn aligned_sum(
        &self,
        a: u128,
        places: usize,
        subtract: bool,
        precision: usize,
        out: &mut Vec<u64>,
    ) -> Option<(Self, bool, usize, bool)> {
        // Keep the low word separate so the two high parts are both
        // below B² and their sum plus carry fits u128.
        let div = crate::limbs::TEN[19 - places] as u128;
        let x = (a / div, (a % div) as u64 * crate::limbs::TEN[places]);
        let y = match self {
            Self::Small(n) => (n / B, (n % B) as u64),
            Self::Large(w) => {
                let &[lo, mid, hi] = w.as_slice() else {
                    return None;
                };
                (hi as u128 * B + mid as u128, lo)
            }
        };
        let reversed = subtract && x < y;
        let (x, y) = if reversed { (y, x) } else { (x, y) };
        let (hi, lo) = if subtract {
            let (lo, borrow) = sub(x.1, y.1, false);
            (x.0 - y.0 - borrow as u128, lo)
        } else {
            let (lo, carry) = add(x.1, y.1, false);
            (x.0 + y.0 + carry as u128, lo)
        };
        if hi >= B * B || (hi == 0 && lo == 0) {
            // Leave a fourth word or the sign of exact zero to the caller.
            return None;
        }
        if hi >= B && precision < 38 {
            // Retain 38 digits, including at least one explicit guard
            // digit. Context::finish performs the only rounding step.
            let drop = crate::bounded::compact::compact_digits(hi) - 19;
            let d = crate::limbs::TEN[drop];
            let q = hi * crate::limbs::TEN[19 - drop] as u128 + (lo / d) as u128;
            return Some((Self::Small(q), reversed, drop, lo % d != 0));
        }
        let q = match hi.checked_mul(B).and_then(|h| h.checked_add(lo as u128)) {
            Some(n) => Self::Small(n),
            None => {
                out.clear();
                out.extend_from_slice(&[lo, (hi % B) as u64, (hi / B) as u64]);
                Self::Large(core::mem::take(out))
            }
        };
        Some((q, reversed, 0, false))
    }
}

/// Shift right by a decimal power d that divides BASE. Each output
/// word is the quotient of one word plus the remainder of its neighbor
/// times BASE/d. Neither depends on a running carry.
#[derive(Clone, Copy)]
struct Shift {
    /// The divisor d.
    divisor: u64,
    /// BASE/d.
    factor: u64,
    /// Rounded-up reciprocal numerator.
    multiplier: u64,
    /// Extra bits of precision beyond the high word.
    shift: u32,
}

impl Shift {
    /// Divide a word below BASE by the selected power.
    #[inline]
    const fn quotient(self, x: u64) -> u64 {
        (mul(x, self.multiplier) >> 64) as u64 >> self.shift
    }

    /// Join the previous quotient to the low digits of the next word.
    #[inline]
    const fn join(self, q: u64, next: u64, high: u64) -> u64 {
        q + (next - high * self.divisor) * self.factor
    }

    /// Shift a nonempty slice and return the discarded digits.
    fn apply(self, a: &[u64], out: &mut [u64]) -> u64 {
        let mut q = self.quotient(a[0]);
        let r = a[0] - q * self.divisor;
        for (slot, &next) in out.iter_mut().zip(&a[1..]) {
            let high = self.quotient(next);
            *slot = self.join(q, next, high);
            q = high;
        }
        out[a.len() - 1] = q;
        r
    }
}

/// For a word x < BASE, floor(x / d) equals floor(x * m / 2^(64+s)).
/// Rounding m up introduces less than 1/d of error, so even a remainder
/// of d-1 cannot carry into the quotient. Index zero is unused.
const SHIFTS: [Shift; 20] = {
    let mut table = [Shift {
        divisor: 1,
        factor: BASE,
        multiplier: 0,
        shift: 0,
    }; 20];
    let mut k = 1;
    while k <= 19 {
        let d = 10u128.pow(k);
        let s = d.ilog2();
        let unit = 1u128 << (64 + s);
        let m = unit.div_ceil(d);
        assert!(m <= u64::MAX as u128 && (m * d - unit) * B < unit);
        table[k as usize] = Shift {
            divisor: d as u64,
            factor: (B / d) as u64,
            multiplier: m as u64,
            shift: s,
        };
        k += 1;
    }
    table
};

/// Combine a with b shifted right by 1..=19 digits. Both fit the
/// precision and a fills it, so a is longer or equal in words.
/// Return the integer part of the magnitude and its fractional numerator.
pub(super) fn shifted_sum<const SUB: bool>(
    a: &[u64],
    b: &[u64],
    places: usize,
    words: &mut Vec<u64>,
) -> (Coeff, u64) {
    let shift = SHIFTS[places];
    let mut q = shift.quotient(b[0]);
    let r = b[0] - q * shift.divisor;
    // Subtracting a nonzero fraction borrows one unit from the integer.
    let mut carry = SUB && r != 0;
    let fraction = if carry { shift.divisor - r } else { r };
    words.clear();
    words.reserve(a.len() + 1);
    words.extend_from_slice(a);
    let (head, rest) = words.split_at_mut(b.len() - 1);
    for (slot, &next) in head.iter_mut().zip(&b[1..]) {
        let high = shift.quotient(next);
        let digit = shift.join(q, next, high);
        (*slot, carry) = if SUB {
            sub(*slot, digit, carry)
        } else {
            add(*slot, digit, carry)
        };
        q = high;
    }
    if update_in::<SUB>(rest, &[q], carry) {
        debug_assert!(!SUB);
        words.push(1);
    }
    (Coeff::pack_reusing(words), fraction)
}

/// Shift by whole words, then multiply by a residual power below BASE.
pub(super) fn scale(a: &[u64], places: usize) -> Coeff {
    let count = places / 19;
    if places.is_multiple_of(19) {
        let mut words = vec![0; count + a.len()];
        words.split_at_mut(count).1.copy_from_slice(a);
        return Coeff::pack(words);
    }
    // A left shift is a whole-word shift followed by a right shift.
    let shift = SHIFTS[19 - places % 19];
    let mut words = vec![0; count + a.len() + 1];
    let r = shift.apply(a, &mut words[count + 1..]);
    words[count] = r * shift.factor;
    Coeff::pack(words)
}

/// Remove places and classify the discarded fraction by its leading digit
/// and the sticky bit below it. The caller handles zero cuts.
pub(super) fn discard(a: &[u64], places: usize) -> (Coeff, bool, core::cmp::Ordering) {
    let (lost, side) = discarded(a, places);
    let mut q = vec![0; a.len() - places / 19];
    let tail = &a[places / 19..];
    if places.is_multiple_of(19) {
        q.copy_from_slice(tail);
    } else {
        SHIFTS[places % 19].apply(tail, &mut q);
    }
    (Coeff::pack(q), lost, side)
}

/// Classify the portion below a decimal cut before overwriting it.
fn discarded(a: &[u64], places: usize) -> (bool, core::cmp::Ordering) {
    let guard = (places - 1) / 19;
    let unit = 10u64.pow(((places - 1) % 19) as u32);
    let (low, rest) = a.split_at(guard);
    let first = rest[0] / unit % 10;
    let more = rest[0] % unit != 0 || low.iter().any(|&w| w != 0);
    let side = first.cmp(&5).then(more.cmp(&false));
    (first != 0 || more, side)
}

/// Number of low decimal zeros in a nonzero coefficient, capped at limit.
pub(super) const fn trailing(words: &[u64], limit: usize) -> usize {
    let mut places = 0;
    let mut i = 0;
    while i < words.len() {
        let digit = words[i];
        i += 1;
        if limit == places {
            break;
        }
        if digit == 0 {
            places += if limit - places < 19 {
                limit - places
            } else {
                19
            };
        } else {
            let mut v = digit;
            while places < limit && v.is_multiple_of(10) {
                places += 1;
                v /= 10;
            }
            break;
        }
    }
    places
}

/// A cyclic transform can recover the overhang with at most a half-size
/// second transform. Keep scratch monotone even when the length jumps.
const fn transform_len(n: usize) -> usize {
    let full = (2 * n).next_power_of_two();
    let half = full / 2;
    if half >= 2 * NTT && 2 * n - half <= half / 4 {
        half
    } else {
        full
    }
}

/// Scratch in words. Above the transform limit, Toom children may still
/// use transforms, so reserve the full worst-case transform bound.
const fn space(n: usize) -> usize {
    if n > ntt::LIMIT {
        16 * n
    } else if n >= NTT {
        4 * n + 3 * transform_len(n)
    } else if n >= TOOM {
        8 * n
    } else if n >= KAR {
        6 * n
    } else {
        0
    }
}

/// Transform eligibility before checking the caller's workspace.
const fn use_transform(n: usize) -> bool {
    // On x86 the first transform and the first full transform after the
    // cyclic range are more expensive than Toom for these widths.
    let prefer_toom = cfg!(target_arch = "x86_64") && (n < 512 || (n > 576 && n <= 832));
    n >= NTT && n <= ntt::LIMIT && !prefer_toom
}

/// Fill a double-width product from equal-width factors.
const fn product(out: &mut [u64], a: &[u64], b: &[u64], s: &mut [u64]) {
    let n = a.len();
    if use_transform(n) {
        let length = transform_len(n);
        if s.len() >= 4 * n + 3 * length {
            ntt::multiply(out, a, b, s, length);
            return;
        }
    }
    if n >= TOOM {
        recursive::toom(out, a, b, s);
    } else {
        kar(out, a, b, s);
    }
}

/// Temporary words for one sequence of products and reductions. The
/// kernels initialize their own temporaries. Always lend exactly the
/// requested prefix since some dispatch decisions depend on its length.
#[derive(Debug, Default)]
pub(super) struct Scratch(Vec<u64>);

impl Scratch {
    /// Grow only at a new high water mark. The contents are unspecified.
    fn words(&mut self, n: usize) -> &mut [u64] {
        if n > self.0.len() {
            // No live data to copy. Release the smaller block before growth.
            self.0 = Vec::new();
            self.0 = vec![0; n];
        }
        &mut self.0[..n]
    }

    /// Consume an owned product. Keep its low words for the remainder and
    /// lend the discarded quotient and the divider disjoint scratch.
    #[inline]
    pub(super) fn reduce(&mut self, product: Coeff, modulus: &Coeff) -> Coeff {
        match (product, modulus) {
            (Coeff::Small(x), Coeff::Small(m)) => Coeff::Small(x % m),
            (small @ Coeff::Small(_), Coeff::Large(_)) => small,
            (Coeff::Large(a), _) => self.reduce_words(a, modulus),
        }
    }

    /// Reduce a promoted product in place, preserving any low shift.
    fn reduce_words(&mut self, mut a: Vec<u64>, modulus: &Coeff) -> Coeff {
        let mut buf = [0; 3];
        let v = modulus.words(&mut buf);
        if a.len() < v.len() {
            return Coeff::Large(a);
        }
        // As in quotient, stripping a common shift doesn't change k.
        let k = a.len() - v.len();
        let skip = v.iter().take_while(|&&word| word == 0).count();
        let u = &mut a[skip..];
        let d = &v[skip..];
        if d.len() == 1 {
            u[0] = short(u, d[0], self.words(k + 1));
        } else {
            let work = division_space(k, d.len());
            let (q, s) = self.words(k + 1 + work).split_at_mut(k + 1);
            divide_many(u, d, q, s);
        }
        a.truncate(v.len());
        Coeff::pack(a)
    }
}

/// Allocate only the result and the scratch required by the square kernel.
pub(super) fn square(a: &[u64], scratch: &mut Scratch) -> Coeff {
    let mut out = vec![0; 2 * a.len()];
    square::write(&mut out, a, scratch.words(square::workspace(a.len())));
    Coeff::pack(out)
}

/// Multiply longer operands in blocks, reusing the same scratch.
pub(super) fn multiply(a: &[u64], b: &[u64], scratch: &mut Scratch) -> Coeff {
    let mut out = vec![0; a.len() + b.len()];
    write_product(&mut out, a, b, scratch);
    Coeff::pack(out)
}

/// The caller provides a zeroed output of exactly a.len() + b.len() words.
fn write_product(out: &mut [u64], a: &[u64], b: &[u64], scratch: &mut Scratch) {
    let (a, b) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let n = a.len();
    if n < KAR {
        school(out, a, b);
    } else if n == b.len() {
        product(out, a, b, scratch.words(space(n)));
    } else {
        let work = scratch.words(3 * n + space(n));
        let (temp, s) = work.split_at_mut(2 * n);
        let (pad, s) = s.split_at_mut(n);
        for (i, chunk) in b.chunks(n).enumerate() {
            let used = n + chunk.len();
            if chunk.len() == n {
                product(temp, a, chunk, s);
            } else if chunk.len() < KAR {
                school(&mut temp[..used], chunk, a);
            } else if 2 * chunk.len() <= n {
                rectangular(&mut temp[..used], a, chunk, pad, s);
            } else {
                pad[..chunk.len()].copy_from_slice(chunk);
                clear(&mut pad[chunk.len()..]);
                product(temp, a, pad, s);
            }
            let carry = update::<false>(&mut out[i * n..i * n + used], &temp[..used]);
            debug_assert!(!carry);
        }
    }
}

/// Exact Euclidean division, with a nonzero canonical divisor.
pub(super) fn quotient(a: &[u64], v: &[u64]) -> (Coeff, Coeff) {
    if a.len() < v.len() {
        return (Coeff::Small(0), Coeff::pack(a.to_vec()));
    }
    // For v = d B^skip, divide the high dividend by d. Its remainder
    // occupies the high part of the result. The low words pass through
    // even if they are nonzero. Keep both parts in one owned buffer.
    let skip = v.iter().take_while(|&&word| word == 0).count();
    let v = &v[skip..];
    let (n, m) = (a.len() - skip, v.len());
    let k = n - m;
    let mut q = vec![0; k + 1];
    if m == 1 {
        let r = short(&a[skip..], v[0], &mut q);
        if skip != 0 {
            let mut result = Vec::with_capacity(skip + 1);
            result.extend_from_slice(&a[..skip]);
            result.push(r);
            return (Coeff::pack(q), Coeff::pack(result));
        }
        return (Coeff::pack(q), Coeff::Small(r as u128));
    }
    let mut result = a.to_vec();
    let u = &mut result[skip..];
    let mut s = vec![0; division_space(k, m)];
    divide_many(u, v, &mut q, &mut s);
    result.truncate(skip + m);
    (Coeff::pack(q), Coeff::pack(result))
}

/// Scratch for an (m+k)-by-m division with m >= 2, excluding the quotient.
/// Zero selects long division. Every block schedule needs at least 3w > 0.
fn division_space(k: usize, m: usize) -> usize {
    if (k < TRUNCATED || m < TRUNCATED) && !skinny(k, m) {
        0
    } else if use_inverse(m + k, m) {
        inverse::space(m)
    } else {
        let w = k.min(m.div_ceil(2));
        3 * w + space(w)
    }
}

/// Write all k+1 quotient words and leave the remainder in the low m words.
const fn divide_many(u: &mut [u64], v: &[u64], q: &mut [u64], s: &mut [u64]) {
    if s.is_empty() {
        long(u, v, q);
    } else {
        inverse::blocks(u, v, q, s);
    }
}

/// Bias by 2^64−B so machine overflow is exactly decimal carry.
#[inline]
const fn add(x: u64, y: u64, carry: bool) -> (u64, bool) {
    let (z, over) = x.wrapping_sub(BASE).overflowing_add(y + carry as u64);
    (if over { z } else { z.wrapping_add(BASE) }, over)
}

/// Increment a rounded coefficient without copying its words.
pub(super) fn increment(words: &mut Vec<u64>) {
    if update_in::<false>(words, &[], true) {
        words.push(1);
    }
}

/// Decimal digits are below 10^19, so y plus the incoming borrow fits.
#[inline]
const fn sub(x: u64, y: u64, borrow: bool) -> (u64, bool) {
    let (z, c) = x.overflowing_sub(y + borrow as u64);
    (if c { z.wrapping_add(BASE) } else { z }, c)
}

/// Exact Toom interpolation only divides by two and three.
#[inline]
const fn divide_digit<const D: u64>(r: u64, digit: u64) -> (u64, u64) {
    let t = digit % D + r * (BASE % D);
    (digit / D + r * (BASE / D) + t / D, t % D)
}

/// Add or subtract with propagation beyond the shorter argument.
#[inline]
const fn update<const SUB: bool>(a: &mut [u64], b: &[u64]) -> bool {
    update_in::<SUB>(a, b, false)
}
/// Propagate an incoming borrow or carry through a chunk.
#[inline]
const fn update_in<const SUB: bool>(a: &mut [u64], b: &[u64], mut c: bool) -> bool {
    let (head, rest) = a.split_at_mut(b.len());
    let mut i = 0;
    while i < b.len() {
        if SUB {
            (head[i], c) = sub(head[i], b[i], c);
        } else {
            (head[i], c) = add(head[i], b[i], c);
        }
        i += 1;
    }
    i = 0;
    while c && i < rest.len() {
        if SUB {
            c = rest[i] == 0;
            rest[i] = if c { BASE - 1 } else { rest[i] - 1 };
        } else {
            c = rest[i] == BASE - 1;
            rest[i] = if c { 0 } else { rest[i] + 1 };
        }
        i += 1;
    }
    c
}

/// Divide a wide sum S = wraps*W² + hi*W + lo by B, W = 2^64.
/// INV and NEXT are the fractional words of W/B. Keeping two for
/// wraps and one for hi and lo gives an underestimate. Even after
/// flooring, S - qB is below W (see radix_engine.py). Its low word
/// therefore suffices, with just one possible correction.
#[inline(always)]
const fn column_split(wraps: u64, low: u128) -> (u128, u64) {
    const INV: u64 = inverse(BASE);
    const NEXT: u64 = (((u128::MAX % B + 1) << 64) / B) as u64;
    let hi = (low >> 64) as u64;
    let lo = low as u64;
    let extra = mul(wraps, NEXT);
    let mid = mul(hi, INV) + lo as u128 + (mul(lo, INV) >> 64) + extra as u64 as u128;
    let q = ((wraps as u128) << 64) + mul(wraps, INV) + hi as u128 + (extra >> 64) + (mid >> 64);
    let r = lo.wrapping_sub((q as u64).wrapping_mul(BASE));
    let correct = r >= BASE;
    (q + correct as u128, if correct { r - BASE } else { r })
}

/// Sum one diagonal before normalizing. Each partial sum is a pair
/// (wraps, low) in radix 2^128. There are at most min(a.len(),b.len())
/// products per column, so wraps is bounded by the shorter slice length.
/// In subtract mode adding B-1-z[k] folds the destination into the column.
/// Complement the resulting digit to subtract the product and propagate
/// its borrow via the same carry. The final carry can reach the guard.
const fn diagonal<const SUB: bool>(z: &mut [u64], a: &[u64], b: &[u64]) {
    let mut carry = 0u128;
    let mut k = 0;
    while k < a.len() + b.len() - 1 {
        let start = (k + 1).saturating_sub(b.len());
        let end = if k < a.len() { k + 1 } else { a.len() };
        let mut wraps = 0u64;
        // Check both diagonal slices once. Pair left[i] with right[n-1-i]
        // so their original indices always sum to k, including the tails
        // of unequal factors.
        let n = end - start;
        let left = a.split_at(start).1.split_at(n).0;
        let right = b.split_at(k + 1 - end).1.split_at(n).0;
        let mut i = 0;
        let mut low = if SUB {
            carry + (BASE - 1 - z[k]) as u128
        } else {
            carry
        };
        while i < n {
            let (v, c) = low.overflowing_add(mul(left[i], right[n - 1 - i]));
            wraps += c as u64;
            low = v;
            i += 1;
        }
        (carry, z[k]) = column_split(wraps, low);
        if SUB {
            z[k] = BASE - 1 - z[k];
        }
        k += 1;
    }
    if SUB {
        // A maximal top digit plus the incoming borrow can be exactly B.
        debug_assert!(carry <= B);
        if carry == B {
            update::<true>(z.split_at_mut(k + 1).1, &[1]);
        } else {
            update::<true>(z.split_at_mut(k).1, &[carry as u64]);
        }
    } else {
        debug_assert!(carry < B);
        z[k] = carry as u64;
    }
}
/// Use a row product for narrow factors.
const fn school(z: &mut [u64], a: &[u64], b: &[u64]) {
    if a.len() >= 14 && b.len() >= 14 {
        return diagonal::<false>(z, a, b);
    }
    let n = b.len();
    clear(z.split_at_mut(n).0);
    let mut i = 0;
    while i < a.len() {
        let row = z.split_at_mut(i).1.split_at_mut(n + 1).0;
        let x = a[i];
        let mut c = 0u64;
        let mut j = 0;
        while j < n {
            let (h, l) = split(x as u128 * b[j] as u128 + row[j] as u128);
            let v = l as u128 + c as u128;
            let over = v >= B;
            row[j] = (v as u64).wrapping_sub(if over { BASE } else { 0 });
            c = h + over as u64;
            j += 1;
        }
        row[n] = c;
        i += 1;
    }
}

/// Widen both operands before multiplying.
#[inline(always)]
const fn mul(x: u64, y: u64) -> u128 {
    x as u128 * y as u128
}

/// Low word of floor((2^128 - 1)/d), for d >= 2^63.
#[inline(always)]
pub(super) const fn inverse(d: u64) -> u64 {
    ((u128::MAX - ((d as u128) << 64)) / d as u128) as u64
}

/// Möller and Granlund, Algorithm 4. x < 2^64 d.
#[inline(always)]
pub(super) const fn divide(x: u128, d: u64, inv: u64) -> (u64, u64) {
    let a = x.wrapping_add(mul((x >> 64) as u64, inv));
    let mut q = ((a >> 64) as u64).wrapping_add(1);
    let mut r = (x as u64).wrapping_sub(q.wrapping_mul(d));
    let over = r > a as u64;
    q = q.wrapping_sub(over as u64);
    r = if over { r.wrapping_add(d) } else { r };
    if r >= d {
        (q.wrapping_add(1), r - d)
    } else {
        (q, r)
    }
}

/// For p < B² the second reciprocal correction is impossible at this radix.
#[inline(always)]
const fn split(p: u128) -> (u64, u64) {
    debug_assert!(p < B * B);
    let a = p + mul((p >> 64) as u64, inverse(BASE));
    let q = (a >> 64) as u64 + 1;
    let r = (p as u64).wrapping_sub(q.wrapping_mul(BASE));
    let over = r > a as u64;
    (q - over as u64, if over { r.wrapping_add(BASE) } else { r })
}

impl Coeff {
    /// Exact product of two coefficients with at most two decimal words each.
    /// Return None for wider inputs so the caller can use the slice kernels.
    #[inline]
    pub(crate) fn short_product(x: u128, y: u128) -> Option<Self> {
        if let Some(z) = x.checked_mul(y) {
            return Some(Self::Small(z));
        }
        if x >= B * B || y >= B * B {
            return None;
        }
        let (a, b) = split(x);
        let (c, d) = split(y);
        let (carry, lo) = split(mul(b, d));
        // Only the middle column can exceed B². It stays below 2B²,
        // which fits u128. The full product is below B⁴.
        let (carry, mid) = column_split(0, mul(a, d) + mul(b, c) + carry as u128);
        let (top, hi) = split(mul(a, c) + carry);
        // The checked multiply already ruled out an inline result.
        Some(Self::Large(if top == 0 {
            vec![lo, mid, hi]
        } else {
            vec![lo, mid, hi, top]
        }))
    }
}

/// Single-word division with a running remainder.
const fn short(u: &[u64], d: u64, q: &mut [u64]) -> u64 {
    let mut i = u.len();
    let mut r;
    if d == 1 {
        while i != 0 {
            i -= 1;
            q[i] = u[i];
        }
        return 0;
    }
    if i <= 3 {
        if i == 0 {
            return 0;
        }
        i -= 1;
        q[i] = u[i] / d;
        r = u[i] % d;
        while i != 0 {
            i -= 1;
            let x = mul(r, BASE) + u[i] as u128;
            q[i] = (x / d as u128) as u64;
            r = (x % d as u128) as u64;
        }
        return r;
    }
    // Approximate W*(r*B + a)/d from below, with less than W absolute error.
    r = 0u64;
    let scale = (B << 64) / d as u128;
    let unit = (2u128 << 64) / d as u128;
    while i != 0 {
        i -= 1;
        let a = u[i];
        let z = (r as u128) * scale + ((a as u128 * unit) >> 1);
        let t = (z >> 64) as u64 + 1;
        let rem = r
            .wrapping_mul(BASE)
            .wrapping_add(a)
            .wrapping_sub(t.wrapping_mul(d));
        let over = rem > z as u64;
        q[i] = t - over as u64;
        r = if over { rem.wrapping_add(d) } else { rem };
    }
    r
}

/// Divide X*B + digit by the two-digit prefix D. X <= D.
/// Saturate the quotient at B-1, retaining the corresponding residual.
#[inline(always)]
const fn estimate(x: u128, digit: u64, prefix: u128, k: u32, d: u64, inv: u64) -> (u64, u128) {
    let t = mul(x as u64, BASE) + digit as u128;
    let h = mul((x >> 64) as u64, BASE) + (t >> 64);
    let shifted = (h << (64 - k)) | (((t as u64) >> k) as u128);
    let mut q = divide(shifted, d, inv).0;
    if q >= BASE {
        q = BASE - 1;
    }
    // The signed error fits in 128 bits even though the original product may not.
    let low = (t as u64 as u128) | (h << 64);
    let mut r = low.wrapping_sub(prefix.wrapping_mul(q as u128));
    while (r as i128) < 0 {
        q -= 1;
        r = r.wrapping_add(prefix);
    }
    (q, r)
}

/// Subtract digit*v from u, returning the outgoing base-B borrow.
#[inline(always)]
const fn submul(u: &mut [u64], v: &[u64], digit: u64) -> u64 {
    let mut carry = 0;
    let mut i = 0;
    let u = u.split_at_mut(v.len()).0;
    if digit == 1 {
        return update::<true>(u, v) as u64;
    }
    // The paired schedule helps Neoverse. On x86-64 the scalar
    // loop keeps register pressure down for long divisors.
    while cfg!(target_arch = "aarch64") && i + 1 < v.len() {
        let (h0, l0) = split(mul(digit, v[i]) + (BASE - 1 - u[i]) as u128);
        let (h1, l1) = split(mul(digit, v[i + 1]) + (BASE - 1 - u[i + 1]) as u128);
        let (d0, c0) = (BASE - 1 - l0).overflowing_sub(carry);
        let (d1, c1) = (BASE - 1 - l1).overflowing_sub(h0 + c0 as u64);
        u[i] = if c0 { d0.wrapping_add(BASE) } else { d0 };
        u[i + 1] = if c1 { d1.wrapping_add(BASE) } else { d1 };
        carry = h1 + c1 as u64;
        i += 2;
    }
    while i < v.len() {
        let (hi, lo) = split(mul(digit, v[i]) + (BASE - 1 - u[i]) as u128);
        let (z, borrow) = (BASE - 1 - lo).overflowing_sub(carry);
        u[i] = if borrow { z.wrapping_add(BASE) } else { z };
        carry = hi + borrow as u64;
        i += 1;
    }
    carry
}

/// Add a divisor to repair a one-unit overestimate.
#[cold]
const fn add_back(u: &mut [u64], v: &[u64]) -> u128 {
    let mut i = 0;
    let mut carry = 0;
    while i < v.len() {
        let t = u[i] as u128 + v[i] as u128 + carry;
        carry = (t >= B) as u128;
        u[i] = (t - carry * B) as u64;
        i += 1;
    }
    carry
}

/// Base case with a packed two-word remainder prefix.
const fn long(u: &mut [u64], v: &[u64], q: &mut [u64]) {
    let l = v.len() - 2;
    let prefix = mul(v[l + 1], BASE) + v[l] as u128;
    // D in [B,B²) has 64..127 bits, so k is in 0..=63.
    let k = 64 - prefix.leading_zeros();
    let d = (prefix >> k) as u64;
    let inv = inverse(d);
    let tail = v.split_at(l).0;
    // Keep the top two remainder limbs packed across iterations.
    let mut x = if u.len() == v.len() + q.len() {
        // A recursive window carries a leading pair already below or equal to D.
        mul(u[u.len() - 1], BASE) + u[u.len() - 2] as u128
    } else {
        u[u.len() - 1] as u128
    };
    let mut j = q.len();
    while j != 0 {
        j -= 1;
        let (mut digit, mut r) = estimate(x, u[j + l], prefix, k, d, inv);
        if l != 0 && digit != 0 {
            let window = u.split_at_mut(j).1.split_at_mut(l).0;
            let c = submul(window, tail, digit) as u128;
            if r < c {
                digit -= 1;
                r += prefix + add_back(window, tail);
            }
            r -= c;
        }
        q[j] = digit;
        x = r;
        debug_assert!(x <= prefix);
    }
    (u[l + 1], u[l]) = split(x);
}

/// Three- or four-word root with no heap temporaries. A three-word
/// input uses 18 extra decimal digits in the seed. For either length,
/// prefix=floor(N/unit²), so (isqrt(prefix)+1)*unit is an upper bound.
/// N exceeds u128::MAX and its floor root has exactly two decimal words.
pub(super) const fn root_leaf(w: &[u64]) -> (u128, u128) {
    let mut a = [0; 4];
    a.split_at_mut(w.len()).0.copy_from_slice(w);
    let (prefix, unit) = if w.len() == 3 {
        (
            a[2] as u128 * (B / 10) + (a[1] / 10) as u128,
            B / 1_000_000_000,
        )
    } else {
        (mul(a[3], BASE) + a[2] as u128, B)
    };
    let mut x = (prefix.isqrt() + 1) * unit;
    if x >= B * B {
        x = B * B - 1;
    }
    loop {
        let (hi, lo) = split(x);
        let mut u = a;
        let mut q = [0; 3];
        long(&mut u, &[lo, hi], &mut q);
        let y = (q[2] as u128 * B + q[1] as u128) * B + q[0] as u128;
        if y >= x {
            return (x, (y - x) * x + mul(u[1], BASE) + u[0] as u128);
        }
        x = (x + y) / 2;
    }
}

/// Multiply a final short divisor fragment by a longer quotient block.
/// Each accumulated prefix fits its own output width, so the carry cannot
/// propagate past the most recent chunk. Two fragment widths fit in pad.
const fn rectangular(out: &mut [u64], q: &[u64], tail: &[u64], pad: &mut [u64], s: &mut [u64]) {
    let t = tail.len();
    let temp = pad.split_at_mut(2 * t).0;
    clear(out);
    let mut offset = 0;
    while offset < q.len() {
        let rest = q.split_at(offset).1;
        let used = if rest.len() >= t {
            product(temp, rest.split_at(t).0, tail, s);
            2 * t
        } else {
            let width = rest.len() + t;
            school(temp.split_at_mut(width).0, rest, tail);
            width
        };
        let overflow = update::<false>(
            out.split_at_mut(offset).1.split_at_mut(used).0,
            temp.split_at(used).0,
        );
        debug_assert!(!overflow);
        offset += t;
    }
}

/// Subtract q times the omitted tail in chunks, retaining one signed guard digit.
const fn subtract_tail(u: &mut [u64], tail: &[u64], q: &[u64], s: &mut [u64]) {
    let k = q.len();
    // For a short quotient, stream the entire rectangular product into
    // the signed window instead of normalizing overlapping chunks.
    if k <= 32 && tail.len() >= 2 * k {
        return diagonal::<true>(u, q, tail);
    }
    let (prod, s) = s.split_at_mut(2 * k);
    let (pad, s) = s.split_at_mut(k);
    // Process disjoint product intervals in two passes. Even an all-zero
    // tail of the dividend can propagate a borrow only linearly per pass.
    let mut start = 0;
    while start < 2 * k && start < tail.len() {
        let mut j = start;
        let mut debt = false;
        while j < tail.len() {
            let rest = tail.split_at(j).1;
            let t = if rest.len() < k { rest.len() } else { k };
            if t == k {
                product(prod, q, rest.split_at(k).0, s);
            } else if t < KAR {
                school(prod.split_at_mut(k + t).0, rest, q);
            } else if 2 * t <= k {
                rectangular(prod.split_at_mut(k + t).0, q, rest, pad, s);
            } else {
                let (lo, hi) = pad.split_at_mut(t);
                lo.copy_from_slice(rest);
                clear(hi);
                product(prod, q, pad, s);
            }
            let last = tail.len() - j <= 2 * k;
            let dst = u.split_at_mut(j).1;
            let window = if last { dst } else { dst.split_at_mut(2 * k).0 };
            debt = update_in::<true>(window, prod.split_at(k + t).0, debt);
            j += 2 * k;
        }
        start += k;
    }
}

/// Consume k digits when the high m digits of u are below v. The high prefix
/// D has k+1 digits, so q < B^k <= D. At most one full correction is needed.
const fn block(u: &mut [u64], v: &[u64], q: &mut [u64], s: &mut [u64]) {
    let m = v.len();
    let k = q.len();
    if k < 2 || m <= k + 1 {
        long(u, v, q);
        return;
    }
    let t = m - k - 1;
    let (tail, d) = v.split_at(t);
    let high = u.split_at_mut(t).1;
    let prefix = high.split_at(k).1;
    if less(prefix, d) {
        fit(high, d, q, s);
        u[m] = 0;
    } else {
        // Prefix equality. Clamping B^k to B^k-1 leaves D + the next k digits.
        debug_assert!(!less(d, prefix));
        let mut i = 0;
        while i < k {
            q[i] = BASE - 1;
            i += 1;
        }
        clear(high.split_at_mut(k).1);
        let carry = update::<false>(high.split_at_mut(k + 1).0, d);
        u[m] = carry as u64;
    }
    let signed = u.split_at_mut(m + 1).0;
    subtract_tail(signed, tail, q, s);
    if signed[m] == BASE - 1 {
        update::<true>(q, &[1]);
        update::<false>(signed, v);
    }
    debug_assert!(signed[m] == 0);
}

/// Long tails amortize the setup of a truncated block earlier. Four
/// quotient widths leave at least two full product chunks after the guard.
const fn skinny(k: usize, m: usize) -> bool {
    k >= 16 && k <= m / 4
}

/// Divide a window of m+k limbs by m, k <= m. Split the quotient, including
/// odd widths, with no rounding up to a multiple of the recursion depth.
const fn fit(u: &mut [u64], v: &[u64], q: &mut [u64], s: &mut [u64]) {
    let k = q.len();
    let m = v.len();
    if k < 8 {
        long(u, v, q);
        return;
    }
    if k <= m / 2 {
        if k >= TRUNCATED || skinny(k, m) {
            block(u, v, q, s);
        } else {
            long(u, v, q);
        }
    } else if k >= RECURSIVE {
        let h = k / 2;
        let (q0, q1) = q.split_at_mut(h);
        block(u.split_at_mut(h).1, v, q1, s);
        block(u.split_at_mut(m + h).0, v, q0, s);
    } else {
        long(u, v, q);
    }
}

/// A full Barrett window reuses the inverse. Near a padding boundary
/// two half-width products can remain cheaper even after several windows.
const fn use_inverse(n: usize, m: usize) -> bool {
    if m < 2048 {
        return false;
    }
    let windows = (n - m) / m;
    let base = 1usize << m.ilog2();
    let extra = m - base;
    // The cyclic repair keeps each repeated product short near the
    // first quarter of a transform interval. Amortize setup there.
    (windows >= 4 && (extra <= 4 || extra >= 3 * base / 4))
        || (windows >= 8 && (extra <= base / 4 || m >= 4096))
        || (windows >= 12 && extra > 8)
}

#[cfg(test)]
mod tests {
    use super::{BASE, inverse, ntt, recursive, use_inverse};

    /// Force each kernel at compile time independently of runtime thresholds.
    const ANSWERS: ([u64; 52], [u64; 52], [u64; 28]) = {
        let d = [BASE - 1; 26];
        let mut t = [0; 52];
        let mut u = [0; 52];
        let mut v = [0; 28];
        let mut s = [0; 524];
        recursive::toom(&mut t, &d, &d, &mut s);
        ntt::multiply(&mut u, &d, &d, &mut s, 64);
        inverse::invert(&d, &mut v, &mut s);
        (t, u, v)
    };

    #[test]
    fn const_large_kernels() {
        // (B^26 - 1)^2 and floor(B^52 / (B^26 - 1)).
        let mut square = [0; 52];
        square[0] = 1;
        square[26] = BASE - 2;
        square[27..].fill(BASE - 1);
        let mut inverse = [0; 28];
        inverse[0] = 1;
        inverse[26] = 1;
        assert_eq!(ANSWERS, (square, square, inverse));
        assert!(!use_inverse(4 * 2048, 2048));
        assert!(use_inverse(5 * 2048, 2048));
        assert!(!use_inverse(5 * 2053, 2053));
        assert!(use_inverse(13 * 2100, 2100));
        assert!(!use_inverse(8 * 2077, 2077));
        assert!(use_inverse(9 * 2077, 2077));
    }
}

#[cfg(test)]
mod cyclic_tests {
    use alloc::vec;

    use super::{BASE, ntt, space, transform_len};

    const REPAIRED: [u64; 36] = {
        let x = [BASE - 1; 18];
        let mut out = [0; 36];
        ntt::multiply(&mut out, &x, &x, &mut [0; 168], 32);
        out
    };

    #[test]
    fn wrap_before_carry() {
        assert_eq!(REPAIRED[0], 1);
        assert!(REPAIRED[1..18].iter().all(|&v| v == 0));
        assert_eq!(REPAIRED[18], BASE - 2);
        assert!(REPAIRED[19..].iter().all(|&v| v == BASE - 1));
    }

    #[test]
    fn cyclic_and_linear_agree() {
        let mut seed = 8217712u64;
        for n in [
            512usize, 513, 516, 517, 536, 575, 576, 577, 640, 641, 1025, 1153, 1280, 4154, 8307,
        ] {
            let mut a = vec![0; n];
            let mut b = vec![0; n];
            for x in a.iter_mut().chain(b.iter_mut()) {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                *x = seed % BASE;
            }
            let mut want = vec![0; 2 * n];
            let mut got = vec![0; 2 * n];
            let full = (2 * n).next_power_of_two();
            ntt::multiply(&mut want, &a, &b, &mut vec![0; 4 * n + 3 * full], full);
            let mut scratch = vec![u64::MAX; space(n)];
            let length = transform_len(n);
            assert_eq!(
                length,
                if n.is_power_of_two() || n == 641 {
                    full
                } else {
                    full / 2
                }
            );
            ntt::multiply(&mut got, &a, &b, &mut scratch, length);
            assert_eq!(got, want, "width {n}");
        }
    }
}

#[cfg(test)]
mod column_tests {
    use num_bigint::BigUint;
    use num_integer::Integer;

    use super::{BASE, column_split};

    #[test]
    fn wide_column_correction() {
        const EXACT: (u128, u64) = column_split(0, BASE as u128);
        assert_eq!(EXACT, (1, 0));
        let base = BigUint::from(BASE);
        for wraps in [0, 1, 2, 3, 13, 47, 128, 4096, u64::MAX / 8] {
            for hi in [0, 1, BASE - 1, BASE, u64::MAX] {
                for lo in [0, 1, BASE - 1, BASE, BASE + 1, u64::MAX] {
                    let low = ((hi as u128) << 64) | lo as u128;
                    let value = (BigUint::from(wraps) << 128usize) + low;
                    let (q, r) = column_split(wraps, low);
                    assert_eq!((BigUint::from(q), BigUint::from(r)), value.div_rem(&base));
                }
            }
        }
    }
}

#[cfg(test)]
mod subtract_tests {
    use super::{BASE, diagonal};

    // - (B²-1)(B⁴-1) mod B⁸. The final column owes B, including a borrow.
    const NEGATIVE: [u64; 8] = {
        let mut z = [0; 8];
        diagonal::<true>(&mut z, &[BASE - 1; 2], &[BASE - 1; 4]);
        z
    };

    #[test]
    fn borrow_reaches_guard() {
        assert_eq!(
            NEGATIVE,
            [BASE - 1, BASE - 1, 0, 0, 1, 0, BASE - 1, BASE - 1]
        );
    }
}

/// Compare rising, flat and falling columns with an independent product.
/// A subtracting pass over the exact output must clear every digit.
#[test]
fn diagonal_windows() {
    use num_bigint::BigUint;

    let base = BigUint::from(BASE);
    let value = |x: &[u64]| x.iter().rev().fold(BigUint::ZERO, |a, &b| a * &base + b);
    for (n, m) in [
        (1, 1),
        (1, 37),
        (14, 15),
        (17, 32),
        (32, 32),
        (39, 80),
        (65, 64),
    ] {
        let mut a = vec![BASE - 1; n];
        let mut b = vec![BASE - 1; m];
        for pattern in 0..2 {
            if pattern == 1 {
                for (i, d) in a.iter_mut().chain(b.iter_mut()).enumerate() {
                    *d = (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) % BASE;
                }
            }
            let expected = value(&a) * value(&b);
            for (x, y) in [(&a, &b), (&b, &a)] {
                let mut z = vec![BASE - 1; n + m];
                diagonal::<false>(&mut z, x, y);
                assert_eq!(value(&z), expected);
                diagonal::<true>(&mut z, x, y);
                assert!(z.iter().all(|&v| v == 0));
            }
        }
    }
}

#[test]
fn scratch_lends_exact_dirty_prefixes() {
    let mut scratch = Scratch::default();
    assert!(scratch.words(0).is_empty());
    assert_eq!(scratch.0.capacity(), 0);
    scratch.words(8192).fill(u64::MAX);
    let storage = scratch.0.as_ptr();
    for n in [64, 129, 7, 384, 33] {
        let a = vec![BASE - 1; n];
        let b = vec![BASE - 3; n + 1];
        let x = Coeff::pack(a.clone()).big();
        let y = Coeff::pack(b.clone()).big();
        assert_eq!(square(&a, &mut scratch).big(), &x * &x);
        let z = multiply(&a, &b, &mut scratch);
        assert_eq!(z.big(), &x * &y);
        assert_eq!(scratch.reduce(z, &Coeff::pack(a)), Coeff::Small(0));
        assert_eq!(scratch.words(n).len(), n);
        assert_eq!(scratch.0.as_ptr(), storage);
        scratch.0.fill(u64::MAX);
    }
}
