//! Square roots in base 10^9. Each step consumes two radix digits.

use super::{Value, Wide, digits, div_small, limbs::low, mul_digit};
use crate::{inspect::zeros, integer::extend};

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
        let mut blocks = [0; 9];
        let mut count = (padding / 18) as usize;
        let mut m = self.m;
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
        let start = head.isqrt();
        let mut q = extend(start);
        let mut r = extend(head - start * start);
        while count > 0 {
            count -= 1;
            (q, r) = step(q, r, blocks[count]);
        }
        let mut z = Self::new(false, q, preferred - shift);
        z.tail = self.tail || r.bit_len() != 0;
        if !z.tail && shift > 0 {
            let n = zeros(q) as i64;
            let trim = if n < shift { n } else { shift };
            z.m = z.cut(trim).0;
            z.e += trim;
        }
        z
    }
}
