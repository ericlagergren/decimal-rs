//! Exact decimal limb arithmetic. The slice kernels borrow the caller's scratch.
//! Only the adapters that construct arbitrary precision results need alloc.
#![expect(
    clippy::indexing_slicing,
    reason = "ranges are bounded by the operand, result and workspace widths"
)]
use alloc::{vec, vec::Vec};

use super::Coeff;

/// Decimal radix. A product and two added digits fit in u128.
pub(super) const BASE: u64 = 10_000_000_000_000_000_000;
/// Widened radix.
const B: u128 = BASE as u128;
/// Karatsuba entry in equal-sized words.
const KAR: usize = if cfg!(target_arch = "aarch64") {
    24
} else {
    16
};
/// Recursive division entry in quotient words.
const RECURSIVE: usize = if cfg!(target_arch = "aarch64") {
    128
} else {
    96
};
/// Minimum quotient width for truncating the divisor.
const TRUNCATED: usize = if cfg!(target_arch = "aarch64") {
    64
} else {
    40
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

/// Shift by whole words, then multiply by a residual power below BASE.
pub(super) fn scale(a: &[u64], places: usize) -> Coeff {
    let count = places / 19;
    let factor = 10u64.pow((places % 19) as u32);
    let mut words = vec![0; count + a.len() + 1];
    let mut carry = 0;
    for (slot, &x) in words[count..].iter_mut().zip(a) {
        (carry, *slot) = split(x as u128 * factor as u128 + carry as u128);
    }
    words[count + a.len()] = carry;
    Coeff::pack(words)
}

/// Remove places and classify the discarded fraction by its leading digit
/// and the sticky bit below it. The caller handles zero cuts.
pub(super) fn discard(a: &[u64], places: usize) -> (Coeff, bool, core::cmp::Ordering) {
    let guard = (places - 1) / 19;
    let unit = 10u64.pow(((places - 1) % 19) as u32);
    let (low, rest) = a.split_at(guard);
    let first = rest[0] / unit % 10;
    let more = rest[0] % unit != 0 || low.iter().any(|&w| w != 0);
    let side = first.cmp(&5).then(more.cmp(&false));
    let mut q = vec![0; a.len() - places / 19];
    let tail = &a[places / 19..];
    if places.is_multiple_of(19) {
        q.copy_from_slice(tail);
    } else {
        short(tail, unit * 10, &mut q);
    }
    (Coeff::pack(q), first != 0 || more, side)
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

/// A Karatsuba recursion needs at most six words per operand word.
const fn space(n: usize) -> usize {
    if n < KAR { 0 } else { 6 * n }
}

/// Fill a double-width product from equal-width factors.
const fn product(out: &mut [u64], a: &[u64], b: &[u64], s: &mut [u64]) {
    kar(out, a, b, s);
}

/// Multiply longer operands in blocks, reusing the same scratch.
pub(super) fn multiply(a: &[u64], b: &[u64]) -> Coeff {
    let (a, b) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let n = a.len();
    let mut out = vec![0; a.len() + b.len()];
    if n < KAR {
        school(&mut out, a, b);
    } else if n == b.len() {
        product(&mut out, a, b, &mut vec![0; space(n)]);
    } else {
        let mut work = vec![0; 3 * n + space(n)];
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
    Coeff::pack(out)
}

/// Exact Euclidean division, with a nonzero canonical divisor.
pub(super) fn quotient(a: &[u64], v: &[u64]) -> (Coeff, Coeff) {
    let (n, m) = (a.len(), v.len());
    if n < m {
        return (Coeff::Small(0), Coeff::pack(a.to_vec()));
    }
    let k = n - m;
    let mut q = vec![0; k + 1];
    if m == 1 {
        let r = short(a, v[0], &mut q);
        return (Coeff::pack(q), Coeff::Small(r as u128));
    }
    let mut u = a.to_vec();
    if k < TRUNCATED || m < TRUNCATED {
        long(&mut u, v, &mut q);
    } else {
        let w = k.min(m.div_ceil(2));
        let mut s = vec![0; 3 * w + space(w)];
        blocks(&mut u, v, &mut q, &mut s);
    }
    u.truncate(m);
    (Coeff::pack(q), Coeff::pack(u))
}
/// Zero the entire slice.
const fn clear(a: &mut [u64]) {
    let mut i = 0;
    while i < a.len() {
        a[i] = 0;
        i += 1;
    }
}
/// Compare words of equal length.
const fn less(a: &[u64], b: &[u64]) -> bool {
    let mut i = a.len();
    while i > 0 {
        i -= 1;
        if a[i] != b[i] {
            return a[i] < b[i];
        }
    }
    false
}
/// Add or subtract with propagation beyond the shorter argument.
#[inline]
const fn update<const SUB: bool>(a: &mut [u64], b: &[u64]) -> bool {
    update_in::<SUB>(a, b, false)
}
/// Propagate an incoming borrow or carry through a chunk.
#[inline]
const fn update_in<const SUB: bool>(a: &mut [u64], b: &[u64], mut c: bool) -> bool {
    let mut i = 0;
    while i < b.len() {
        if SUB {
            let (z, borrow) = a[i].overflowing_sub(b[i] + c as u64);
            a[i] = if borrow { z.wrapping_add(BASE) } else { z };
            c = borrow;
        } else {
            let z = a[i] as u128 + b[i] as u128 + c as u128;
            c = z >= B;
            a[i] = (z as u64).wrapping_sub(if c { BASE } else { 0 });
        }
        i += 1;
    }
    while c && i < a.len() {
        if SUB {
            c = a[i] == 0;
            a[i] = if c { BASE - 1 } else { a[i] - 1 };
        } else {
            c = a[i] == BASE - 1;
            a[i] = if c { 0 } else { a[i] + 1 };
        }
        i += 1;
    }
    c
}

/// |lo-hi| in a single pass after comparison. The high half may be one shorter.
const fn difference(dst: &mut [u64], lo: &[u64], hi: &[u64]) -> bool {
    let n = lo.len();
    let m = hi.len();
    let neg = (n == m || lo[n - 1] == 0) && less(lo.split_at(m).0, hi);
    let mut borrow = false;
    let mut i = 0;
    while i < m {
        let (x, y) = if neg { (hi[i], lo[i]) } else { (lo[i], hi[i]) };
        let (z, c) = x.overflowing_sub(y + borrow as u64);
        dst[i] = if c { z.wrapping_add(BASE) } else { z };
        borrow = c;
        i += 1;
    }
    if n > m {
        dst[m] = lo[m] - borrow as u64;
    }
    neg
}
/// Split x*y+slot independently of the previous limb's carry.
const fn school(z: &mut [u64], a: &[u64], b: &[u64]) {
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

/// Difference-form Karatsuba. Low and high products go straight into output.
const fn kar(z: &mut [u64], a: &[u64], b: &[u64], s: &mut [u64]) {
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

/// Widen both operands before multiplying.
#[inline(always)]
const fn mul(x: u64, y: u64) -> u128 {
    x as u128 * y as u128
}

/// Low word of floor((2^128 - 1)/d), for d >= 2^63.
#[inline(always)]
const fn inverse(d: u64) -> u64 {
    ((u128::MAX - ((d as u128) << 64)) / d as u128) as u64
}

/// Möller and Granlund, Algorithm 4. x < 2^64 d.
#[inline(always)]
const fn divide(x: u128, d: u64, inv: u64) -> (u64, u64) {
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
    while i < v.len() {
        // Split the product independently of the previous borrow.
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
        if k >= TRUNCATED {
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

/// Produce the leading word and consume partial and full quotient windows.
const fn blocks(u: &mut [u64], v: &[u64], q: &mut [u64], s: &mut [u64]) {
    let m = v.len();
    let mut k = q.len() - 1;
    let top = u.split_at_mut(k).1;
    if less(top, v) {
        q[k] = 0;
    } else {
        long(top, v, q.split_at_mut(k).1);
    }
    // Strip a partial leading block first. A full leading zero block would
    // otherwise force a second recursive division for a 2m-by-m input.
    while k != 0 {
        let width = if k.is_multiple_of(m) { m } else { k % m };
        let i = k - width;
        let window = u.split_at_mut(i).1.split_at_mut(m + width).0;
        let out = q.split_at_mut(i).1.split_at_mut(width).0;
        fit(window, v, out, s);
        k = i;
    }
}
