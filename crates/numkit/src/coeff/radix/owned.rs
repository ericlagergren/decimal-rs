//! Kernels that consume a promoted coefficient. Preserve the allocation
//! while the result stays promoted, subject to the usual packing policy.

use alloc::vec::Vec;

use super::{
    Coeff, SHIFTS, Scratch, add, len, long, short, split, sub, update, update_in, write_product,
};
use crate::limbs::TEN;

/// Multiply by 10^places, moving high words before overwriting low ones.
fn scale(a: &mut Vec<u64>, places: usize) {
    let count = places / 19;
    if count != 0 {
        let n = a.len();
        if n + count > a.capacity() {
            // Growing and then shifting would copy every word twice.
            let extra = usize::from(!places.is_multiple_of(19));
            let mut out = Vec::with_capacity(n + count + extra);
            out.resize(count, 0);
            out.extend_from_slice(a);
            *a = out;
        } else {
            a.resize(n + count, 0);
            a.copy_within(..n, count);
            a[..count].fill(0);
        }
    }
    let factor = TEN[places % 19];
    if factor != 1 {
        multiply_word(a, factor);
    }
}

/// A single row can overwrite each input immediately after reading it.
fn multiply_word(a: &mut Vec<u64>, factor: u64) {
    let mut carry = 0;
    for x in &mut *a {
        // Split independent products first. Only the cheaper decimal
        // addition depends on the preceding word.
        let (high, low) = split(*x as u128 * factor as u128);
        let (word, over) = add(low, carry, false);
        *x = word;
        carry = high + u64::from(over);
    }
    if carry != 0 {
        a.push(carry);
    }
}

/// Add or subtract b times a decimal power. Feed the scaled digits
/// directly into the sum, including a possible high word.
fn combine<const SUB: bool>(a: &mut Vec<u64>, b: &[u64], places: usize) -> bool {
    let count = places / 19;
    let n = count + b.len();
    if n > a.len() {
        a.resize(n, 0);
    }
    if places.is_multiple_of(19) {
        return update::<SUB>(&mut a[count..], b);
    }
    let mut high = 0;
    let mut carry = false;
    let factor = TEN[places % 19] as u128;
    for (slot, &word) in a[count..].iter_mut().zip(b) {
        let (next, low) = split(word as u128 * factor + high as u128);
        high = next;
        (*slot, carry) = if SUB {
            sub(*slot, low, carry)
        } else {
            add(*slot, low, carry)
        };
    }
    if high == 0 {
        return update_in::<SUB>(&mut a[n..], &[], carry);
    }
    if n == a.len() {
        a.push(0);
    }
    update_in::<SUB>(&mut a[n..], &[high], carry)
}

/// Discard low digits in place, reading each neighbor before writing it.
/// The caller retains at least one digit. Report a nonzero discarded tail.
fn truncate(a: &mut Vec<u64>, places: usize) -> bool {
    let count = places / 19;
    let mut lost = a[..count].iter().any(|&v| v != 0);
    a.copy_within(count.., 0);
    a.truncate(a.len() - count);
    if !places.is_multiple_of(19) {
        let shift = SHIFTS[places % 19];
        let mut q = shift.quotient(a[0]);
        lost |= q * shift.divisor != a[0];
        for i in 1..a.len() {
            let next = a[i];
            let high = shift.quotient(next);
            a[i - 1] = shift.join(q, next, high);
            q = high;
        }
        let last = a.len() - 1;
        a[last] = q;
        a.truncate(len(a));
    }
    lost
}

impl Coeff {
    /// Align and combine two magnitudes. A final borrow leaves the
    /// complement of the result in a, so reverse its sign and negate it.
    pub(crate) fn accumulate(mut a: Vec<u64>, b: &Self, gap: i64, subtract: bool) -> (Self, bool) {
        Self::accumulate_into(&mut a, b, gap, subtract)
    }

    /// Keep temporary words available even when the sum cancels.
    fn accumulate_into(a: &mut Vec<u64>, b: &Self, gap: i64, subtract: bool) -> (Self, bool) {
        if gap > 0 && a.as_slice() != [0] {
            scale(a, gap as usize);
        }
        if *b == Self::Small(0) {
            return (Self::pack_reusing(a), false);
        }
        let places = (-gap).max(0) as usize;
        let mut buf = [0; 3];
        let b = b.words(&mut buf);
        let reversed = if subtract {
            let borrow = combine::<true>(a, b, places);
            if borrow {
                let mut c = false;
                for digit in &mut *a {
                    (*digit, c) = sub(0, *digit, c);
                }
            }
            borrow
        } else {
            if combine::<false>(a, b, places) {
                a.push(1);
            }
            false
        };
        (Self::pack_reusing(a), reversed)
    }

    /// Preserve the left operand as the product buffer. Wider kernels
    /// require disjoint inputs, so save the original row before writing.
    pub(crate) fn product_owned(mut a: Vec<u64>, b: &Self) -> Self {
        let mut buf = [0; 3];
        let b = b.words(&mut buf);
        if let &[word] = b {
            multiply_word(&mut a, word);
            return Self::pack(a);
        }
        if a.capacity() < a.len() + b.len() {
            // Growth already requires new storage. Read the old row
            // directly instead of making a second copy of it.
            return super::multiply(&a, b, &mut Scratch::default());
        }
        let mut local = [0; 16];
        let saved;
        let left = if a.len() <= local.len() {
            let row = &mut local[..a.len()];
            row.copy_from_slice(&a);
            &*row
        } else {
            saved = a.clone();
            saved.as_slice()
        };
        a.clear();
        a.resize(left.len() + b.len(), 0);
        write_product(&mut a, left, b, &mut Scratch::default());
        Self::pack(a)
    }

    /// The default 16-digit division needs 17 or 18 quotient digits.
    /// The scaled dividend is at most one word longer than the divisor,
    /// so the quotient and the extra leading zero fit in two words.
    pub(crate) fn quotient_owned(mut a: Vec<u64>, b: &Self, shift: i64) -> (Self, bool) {
        let mut sticky = false;
        if shift < 0 {
            sticky = truncate(&mut a, (-shift) as usize);
        } else {
            scale(&mut a, shift as usize);
        }
        let mut buf = [0; 3];
        let v = b.words(&mut buf);
        let mut q = [0; 2];
        if let &[word] = v {
            sticky |= short(&a, word, &mut q) != 0;
        } else {
            let n = a.len() - v.len() + 1;
            long(&mut a, v, &mut q[..n]);
            sticky |= len(&a[..v.len()]) != 0;
        }
        debug_assert_eq!(q[1], 0);
        (Self::Small(q[0] as u128), sticky)
    }

    /// Align the dividend in its own storage and reduce in place.
    pub(crate) fn remainder_owned(mut a: Vec<u64>, b: &Self, gap: i64) -> Self {
        let scaled;
        let modulus = if gap < 0 {
            scaled = b.scale((-gap) as usize);
            &scaled
        } else {
            scale(&mut a, gap as usize);
            b
        };
        // For nearby widths, the discarded quotient fits on the stack.
        let mut buf = [0; 3];
        let v = modulus.words(&mut buf);
        if a.len() < v.len() {
            return Self::Large(a);
        }
        let n = a.len() - v.len() + 1;
        if v.len() >= 2 && n <= 2 {
            long(&mut a, v, &mut [0; 2][..n]);
            a.truncate(v.len());
            return Self::pack(a);
        }
        Scratch::default().reduce(Self::Large(a), modulus)
    }
}

impl Coeff {
    /// The result already owns its coefficient. Classify the tail before
    /// overwriting it and retain any storage released by demotion.
    pub(crate) fn discard_owned(
        self,
        cut: i64,
        sticky: bool,
        digits: i64,
        spare: &mut Vec<u64>,
    ) -> (Self, bool, core::cmp::Ordering) {
        use core::cmp::Ordering;
        if cut == 0 {
            return (self, sticky, Ordering::Less);
        }
        let Self::Large(mut a) = self else {
            return self.discard_known(cut, sticky, digits);
        };
        if cut > digits {
            *spare = a;
            return (Self::Small(0), true, Ordering::Less);
        }
        let (lost, half) = super::discarded(&a, cut as usize);
        truncate(&mut a, cut as usize);
        let q = Self::pack_reusing(&mut a);
        if a.capacity() > spare.capacity() {
            *spare = a;
        }
        (q, lost || sticky, half.then(sticky.cmp(&false)))
    }
}

/// Storage shared by successive destination operations. The result may
/// temporarily take ownership of words until the next call.
#[derive(Debug, Default)]
pub struct Workspace {
    /// Result coefficient or spare capacity behind an inline result.
    pub(crate) words: Vec<u64>,
    /// Scaled dividend or modulus.
    temp: Vec<u64>,
    /// Recursive multiplication and division scratch.
    scratch: Scratch,
    /// Only persistent destinations can amortize a transform plan.
    plan: Option<super::ntt::Plan>,
}

impl Workspace {
    /// Enable root retention for a caller-owned buffer.
    pub(crate) fn buffered() -> Self {
        Self {
            plan: Some(super::ntt::Plan::default()),
            ..Self::default()
        }
    }

    /// Copy the coefficient into the destination without cloning its Vec.
    pub(crate) fn copy(&mut self, a: &Coeff) -> Coeff {
        match a {
            Coeff::Small(n) => Coeff::Small(*n),
            Coeff::Large(v) => {
                self.words.clone_from(v);
                Coeff::Large(core::mem::take(&mut self.words))
            }
        }
    }

    /// Combine nonzero and zero magnitudes at the preferred exponent.
    pub(crate) fn sum(&mut self, a: &Coeff, b: &Coeff, gap: i64, subtract: bool) -> (Coeff, bool) {
        self.words.clear();
        self.words.extend_from_slice(a.words(&mut [0; 3]));
        Coeff::accumulate_into(&mut self.words, b, gap, subtract)
    }

    /// Multiply into a cleared output, retaining recursive scratch.
    pub(crate) fn product(&mut self, a: &Coeff, b: &Coeff) -> Coeff {
        self.multiply(a, b);
        Coeff::pack_reusing(&mut self.words)
    }

    /// Add directly into a nonzero product without first packing it.
    pub(crate) fn fused(
        &mut self,
        a: &Coeff,
        b: &Coeff,
        c: &Coeff,
        gap: i64,
        subtract: bool,
    ) -> (Coeff, bool) {
        self.multiply(a, b);
        self.words.truncate(len(&self.words));
        Coeff::accumulate_into(&mut self.words, c, gap, subtract)
    }

    /// Leave the full product in words, including any leading zero.
    fn multiply(&mut self, a: &Coeff, b: &Coeff) {
        let (mut left, mut right) = ([0; 3], [0; 3]);
        let (a, b) = (a.words(&mut left), b.words(&mut right));
        self.words.clear();
        self.words.resize(a.len() + b.len(), 0);
        if let Some(plan) = &mut self.plan
            && plan.product(&mut self.words, a, b, &mut self.scratch)
        {
            return;
        }
        write_product(&mut self.words, a, b, &mut self.scratch);
    }

    /// Generate a guarded quotient. A negative shift truncates the
    /// dividend before division, so its low digits also contribute sticky.
    pub(crate) fn quotient(&mut self, a: &Coeff, b: &Coeff, shift: i64) -> (Coeff, bool, usize) {
        self.temp.clear();
        self.temp.extend_from_slice(a.words(&mut [0; 3]));
        let mut sticky = false;
        if shift < 0 {
            sticky = truncate(&mut self.temp, (-shift) as usize);
        } else {
            scale(&mut self.temp, shift as usize);
        }
        let mut buf = [0; 3];
        let d = b.words(&mut buf);
        let k = self.temp.len() - d.len();
        self.words.resize(k + 1, 0);
        if let &[word] = d {
            sticky |= short(&self.temp, word, &mut self.words) != 0;
        } else {
            let s = self.scratch.words(super::division_space(k, d.len()));
            super::divide_many(&mut self.temp, d, &mut self.words, s);
            sticky |= len(&self.temp[..d.len()]) != 0;
        }
        if !sticky && shift > 0 {
            self.words.truncate(len(&self.words));
            let zeros = super::trailing(&self.words, shift as usize);
            truncate(&mut self.words, zeros);
            return (Coeff::pack_reusing(&mut self.words), sticky, zeros);
        }
        (Coeff::pack_reusing(&mut self.words), sticky, 0)
    }

    /// Compute the truncating remainder when the quotient is known to fit.
    pub(crate) fn remainder(&mut self, a: &Coeff, b: &Coeff, gap: i64) -> Coeff {
        self.words.clear();
        self.words.extend_from_slice(a.words(&mut [0; 3]));
        let mut buf = [0; 3];
        let mut d = b.words(&mut buf);
        if gap < 0 {
            self.temp.clear();
            self.temp.extend_from_slice(d);
            scale(&mut self.temp, (-gap) as usize);
            d = &self.temp;
        } else {
            scale(&mut self.words, gap as usize);
        }
        if self.words.len() >= d.len() {
            let k = self.words.len() - d.len();
            let space = if d.len() == 1 {
                0
            } else {
                super::division_space(k, d.len())
            };
            let (q, s) = self.scratch.words(k + 1 + space).split_at_mut(k + 1);
            if let &[word] = d {
                self.words[0] = short(&self.words, word, q);
            } else {
                super::divide_many(&mut self.words, d, q, s);
            }
            self.words.truncate(d.len());
        }
        Coeff::pack_reusing(&mut self.words)
    }
}
