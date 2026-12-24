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
        if gap > 0 {
            scale(&mut a, gap as usize);
        }
        if *b == Self::Small(0) {
            return (Self::Large(a), false);
        }
        let places = (-gap).max(0) as usize;
        let mut buf = [0; 3];
        let b = b.words(&mut buf);
        let reversed = if subtract {
            let borrow = combine::<true>(&mut a, b, places);
            if borrow {
                let mut c = false;
                for digit in &mut a {
                    (*digit, c) = sub(0, *digit, c);
                }
            }
            borrow
        } else {
            if combine::<false>(&mut a, b, places) {
                a.push(1);
            }
            false
        };
        (Self::pack(a), reversed)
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
        write_product(a, left, b, &mut Scratch::default())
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
