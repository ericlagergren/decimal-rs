//! Block square and cube roots. Both consume eighteen input digits per step.

use super::{Value, Wide, digits, div_small, limbs::low, mul_digit};
use crate::traits::{inspect::zeros, integer::extend};

/// Nine digits of the root and eighteen of its square fit in one limb.
const BASE: u64 = 1_000_000_000;
/// Radix for the input blocks.
const BLOCK: u64 = BASE * BASE;

/// If the prefix is q² + r, bring down the next block and find the
/// greatest d with (2qB+d)d <= n = rB² + block. Dropping d² and
/// truncating both n and 2qB by the same binary shift gives an upper
/// bound on d. Keep 63 divisor bits so the dividend fits in u128.
pub(crate) const fn step(q: Wide, r: Wide, block: u64) -> (Wide, Wide) {
    let prefix = mul_digit(q, BASE);
    if r.bit_len() == 0 && block == 0 {
        return (prefix, Wide::ZERO);
    }
    let n = mul_digit(r, BLOCK).wrapping_add(extend(block as u128));
    let twice = prefix.wrapping_add(prefix);
    let shift = twice.bit_len().saturating_sub(63);
    let hi = low(n.wrapping_shr(shift).into_limbs());
    let den = low(twice.wrapping_shr(shift).into_limbs());
    let estimate = (hi / den) as u64;
    let mut d = if estimate < BASE { estimate } else { BASE - 1 };
    loop {
        let digit = extend(d as u128);
        let trial = mul_digit(twice.wrapping_add(digit), d);
        if let Some(rem) = n.checked_sub(trial) {
            return (prefix.wrapping_add(digit), rem);
        }
        d -= 1;
    }
}

impl Value {
    /// Retain a guard digit and a sticky remainder. The input has at
    /// most 155 digits and the requested precision is at most 77.
    /// Work in blocks so even the 156-digit scaled input needs no U1024.
    #[expect(
        clippy::indexing_slicing,
        reason = "at most nine blocks of eighteen digits"
    )]
    pub(crate) const fn sqrt(self, precision: i64) -> Self {
        let preferred = self.e.div_euclid(2);
        if self.m.bit_len() == 0 {
            return Self::new(self.neg, Wide::ZERO, preferred);
        }
        let odd = self.e.rem_euclid(2);
        let need = precision + 1 - (digits(self.m) + odd + 1) / 2;
        let shift = if need > 0 { need } else { 0 };
        let padding = 2 * shift + odd;
        let (head, blocks, mut count) = blocks::<9>(self.m, padding);
        let start = head.isqrt();
        let mut q = extend(start);
        let mut r = extend(head - start * start);
        while count > 0 {
            count -= 1;
            (q, r) = step(q, r, blocks[count]);
        }
        self.finish_root(q, preferred, shift, r.bit_len() != 0)
    }

    /// Keep the preferred exponent of an exact root.
    const fn finish_root(self, q: Wide, preferred: i64, shift: i64, remainder: bool) -> Self {
        let mut z = Self::new(self.neg, q, preferred - shift);
        z.tail = self.tail || remainder;
        if !z.tail && shift > 0 {
            let n = zeros(q) as i64;
            let trim = if n < shift { n } else { shift };
            z.m = z.cut(trim).0;
            z.e += trim;
        }
        z
    }
}

/// Split a nonzero decimal integer with implicit trailing zeros into
/// a native leading pair and a little-endian stack of remaining blocks.
#[expect(
    clippy::indexing_slicing,
    reason = "N covers the scaled radicand and the input is nonzero"
)]
const fn blocks<const N: usize>(input: Wide, padding: i64) -> (u128, [u64; N], usize) {
    let mut blocks = [0; N];
    let mut count = (padding / 18) as usize;
    let mut m = input;
    let mut scale = 10u64.pow((padding % 18) as u32);
    while m.bit_len() != 0 {
        let (rest, part) = div_small(m, BLOCK / scale);
        blocks[count] = part * scale;
        count += 1;
        m = rest;
        scale = 1;
    }
    let mut head = blocks[count - 1] as u128;
    count -= 1;
    if count > 0 {
        count -= 1;
        head = head * BLOCK as u128 + blocks[count] as u128;
    }

    (head, blocks, count)
}

/// With a 78-digit root the trial increment needs at most 163 digits.
type Trial = ruint::Uint<576, 9>;

/// Widen a root square before appending the next block.
const fn trial(x: Wide) -> Trial {
    let [a, b, c, d, e, f, g, h] = x.into_limbs();
    Trial::from_limbs([a, b, c, d, e, f, g, h, 0])
}

/// Append a block or multiply a trial divisor by a single digit.
#[expect(clippy::indexing_slicing, reason = "the loop traverses the nine limbs")]
const fn append(x: Trial, k: u64, add: u64) -> Trial {
    let mut a = x.into_limbs();
    let mut carry = add as u128;
    let mut i = 0;
    while i < a.len() {
        carry += a[i] as u128 * k as u128;
        a[i] = carry as u64;
        carry >>= 64;
        i += 1;
    }
    Trial::from_limbs(a)
}

/// Leading two words after a common shift of the dividend and divisor.
const fn leading(x: Trial, shift: usize) -> u128 {
    let [lo, hi, ..] = x.wrapping_shr(shift).into_limbs();
    lo as u128 | ((hi as u128) << 64)
}

impl Value {
    /// Real cube root in base B = 10^6. For P = qB the next digit is
    /// maximal subject to d(3P² + 3Pd + d²) <= rB³ + block. The
    /// leading linear term gives an upper estimate as in the square root.
    #[expect(
        clippy::indexing_slicing,
        reason = "234 digits occupy at most thirteen blocks"
    )]
    pub(crate) const fn cbrt(self, precision: i64) -> Self {
        const B: u64 = 1_000_000;
        let preferred = self.e.div_euclid(3);
        if self.m.bit_len() == 0 {
            return Self::new(self.neg, Wide::ZERO, preferred);
        }
        let rem = self.e.rem_euclid(3);
        let shift = precision + 1 - (digits(self.m) + rem + 2) / 3;
        let (head, words, mut count) = blocks::<13>(self.m, 3 * shift + rem);
        let mut lo = 0u128;
        let mut hi = 1_000_000_000_000u128;
        while hi - lo > 1 {
            let mid = (hi + lo) / 2;
            if mid * mid * mid <= head {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let mut q = extend(lo);
        let mut r = trial(extend(head - lo * lo * lo));
        while count > 0 {
            count -= 1;
            let n = append(r, BLOCK, words[count]);
            let p = mul_digit(q, B);
            if n.bit_len() == 0 {
                q = p;
                continue;
            }
            // q has at most 72 digits before the final step.
            let divisor = append(trial(super::product_256(q, q)), 3 * B * B, 0);
            let k = divisor.bit_len().saturating_sub(63);
            let estimate = (leading(n, k) / leading(divisor, k)) as u64;
            let mut d = if estimate < B { estimate } else { B - 1 };
            loop {
                let correction = append(trial(p), 3 * d, d * d);
                let cost = append(divisor.wrapping_add(correction), d, 0);
                if let Some(rest) = n.checked_sub(cost) {
                    r = rest;
                    q = p.wrapping_add(extend(d as u128));
                    break;
                }
                d -= 1;
            }
        }
        self.finish_root(q, preferred, shift, r.bit_len() != 0)
    }
}
