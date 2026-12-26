//! Expected results of the interchange formats, for tests alone.
//!
//! The model follows the text of the General Decimal Arithmetic
//! specification and of IEEE 754. It holds each result as an exact integer
//! times a power of ten, and rounds that once. It calls no other code of the
//! crate, not even to read an operand or to choose a rounding direction.
//!
//! Where the standards leave a choice, the model takes the one that the
//! public documentation and tests of the crate describe:
//! - zero times infinity is invalid even beside a NaN,
//! - the sum of two products searches its operands for a NaN from left to right,
//! - a diagnostic never changes its sign, not even in a subtraction,
//! - `scaleb` accepts every power, and quotients and roots use every mode.
#![expect(
    clippy::indexing_slicing,
    reason = "a test may panic, and its message names the index"
)]

use core::cmp::Ordering;
use std::{vec, vec::Vec};

use ruint::{Uint, aliases::U256};

use super::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Bits96, Decoded, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256,
    Kind, Rounding, Status,
};

mod boundaries;
mod limits;
mod neighbors;
mod operands;
mod specification;
pub(super) use operands::Case;

/// Every rounding mode.
pub(super) const MODES: [Rounding; 10] = [
    Rounding::HalfEven,
    Rounding::HalfUp,
    Rounding::HalfDown,
    Rounding::HalfCeiling,
    Rounding::HalfFloor,
    Rounding::Down,
    Rounding::Up,
    Rounding::Floor,
    Rounding::Ceiling,
    Rounding::ZeroFiveUp,
];

/// The fields of one interchange word.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Number {
    /// Coefficient times a power of ten.
    Finite {
        neg: bool,
        coeff: U256,
        exp: i64,
    },
    Infinite {
        neg: bool,
    },
    /// A diagnostic with at most P - 1 digits.
    Nan {
        neg: bool,
        signaling: bool,
        payload: U256,
    },
}

impl Number {
    /// Coefficient times a power of ten.
    pub(super) fn finite(neg: bool, coeff: U256, exp: i64) -> Self {
        Self::Finite { neg, coeff, exp }
    }

    /// The same number with another sign.
    fn signed(mut self, sign: bool) -> Self {
        let (Self::Finite { neg, .. } | Self::Infinite { neg } | Self::Nan { neg, .. }) = &mut self;
        *neg = sign;
        self
    }

    /// Clear the sign.
    pub(super) fn abs(self) -> Self {
        self.signed(false)
    }

    /// Reverse the sign.
    pub(super) fn negated(self) -> Self {
        let (Self::Finite { neg, .. } | Self::Infinite { neg } | Self::Nan { neg, .. }) = self;
        self.signed(!neg)
    }
}

impl From<Decoded> for Number {
    fn from(x: Decoded) -> Self {
        let (neg, coeff) = (x.neg, U256::from(x.coeff));
        match x.kind {
            Kind::Finite => Self::finite(neg, coeff, x.exp),
            Kind::Infinite => Self::Infinite { neg },
            Kind::Quiet | Kind::Signaling => Self::Nan {
                neg,
                signaling: x.kind == Kind::Signaling,
                payload: coeff,
            },
        }
    }
}

/// A result and every condition that it raises.
pub(super) type Answer = (Number, Status);

/// The result of an invalid operation.
fn invalid(more: Status) -> Answer {
    let z = Number::Nan {
        neg: false,
        signaling: false,
        payload: U256::ZERO,
    };
    (z, Status::INVALID_OPERATION | more)
}

/// The first signaling operand takes precedence over the first quiet one.
/// The result keeps its sign and payload.
fn diagnostic(args: &[Number]) -> Option<Answer> {
    let find = |wanted| {
        args.iter().find_map(|x| match *x {
            Number::Nan {
                neg,
                signaling,
                payload,
            } if signaling == wanted => Some(Number::Nan {
                neg,
                signaling: false,
                payload,
            }),
            _ => None,
        })
    };
    if let Some(z) = find(true) {
        return Some((z, Status::INVALID_OPERATION));
    }
    find(false).map(|z| (z, Status::EMPTY))
}

/// Whether the rounding algorithm adds one to the magnitude of the kept
/// digits. The discarded part is nonzero, and its order is relative to half a
/// unit.
fn increments(neg: bool, last: u64, discarded: Ordering, r: Rounding) -> bool {
    match r {
        Rounding::Down => false,
        Rounding::Up => true,
        Rounding::HalfUp => discarded != Ordering::Less,
        Rounding::HalfDown => discarded == Ordering::Greater,
        Rounding::HalfCeiling => {
            discarded == Ordering::Greater || discarded == Ordering::Equal && !neg
        }
        Rounding::HalfFloor => {
            discarded == Ordering::Greater || discarded == Ordering::Equal && neg
        }
        Rounding::HalfEven => {
            discarded == Ordering::Greater || discarded == Ordering::Equal && last % 2 == 1
        }
        Rounding::Ceiling => !neg,
        Rounding::Floor => neg,
        Rounding::ZeroFiveUp => last == 0 || last == 5,
    }
}

/// An unrounded number. A tail adds less than one unit to the magnitude.
#[derive(Clone, Copy, Debug)]
pub(super) struct Exact<const B: usize, const L: usize> {
    pub(super) neg: bool,
    pub(super) coeff: Uint<B, L>,
    pub(super) exp: i64,
    pub(super) tail: bool,
}

/// An operand of a sum or of a comparison.
#[derive(Clone, Copy)]
enum Term<const B: usize, const L: usize> {
    Infinite(bool),
    Finite(Exact<B, L>),
}

impl<const B: usize, const L: usize> Term<B, L> {
    fn negated_if(self, negate: bool) -> Self {
        match self {
            Self::Infinite(neg) => Self::Infinite(neg != negate),
            Self::Finite(x) => Self::Finite(Exact {
                neg: x.neg != negate,
                ..x
            }),
        }
    }
}

/// The parameters of one format, all derived from its storage bits.
///
/// Integers of B bits must hold 4 P digits, which are enough for every
/// operation.
#[derive(Debug)]
pub(super) struct Model<const B: usize, const L: usize> {
    /// Storage bits.
    k: usize,
    /// Precision in digits.
    pub(super) p: i64,
    /// Largest adjusted exponent.
    pub(super) emax: i64,
    /// Every power of ten that fits.
    tens: Vec<Uint<B, L>>,
    /// The three digits of each declet.
    digits: Vec<u16>,
    /// The canonical declet of each three digits.
    declets: Vec<u16>,
}

/// Decode a declet with the rows of IEEE 754-2019 table 3.3. The bits have
/// the names p q r s t u v w x y in the original description.
fn declet(b: u16) -> u16 {
    let bits = |at: u32, n: u32| (b >> at) & ((1 << n) - 1);
    let (pqr, stu, wxy) = (bits(7, 3), bits(4, 3), bits(0, 3));
    let (pq, st) = (bits(8, 2) << 1, bits(5, 2) << 1);
    let (r, u, y) = (bits(7, 1), bits(4, 1), bits(0, 1));
    let (a, b, c) = match (bits(3, 1), bits(1, 2), bits(5, 2)) {
        (0, ..) => (pqr, stu, wxy),
        (_, 0, _) => (pqr, stu, 8 + y),
        (_, 1, _) => (pqr, 8 + u, st + y),
        (_, 2, _) => (8 + r, stu, pq + y),
        (_, _, 0) => (8 + r, 8 + u, pq + y),
        (_, _, 1) => (8 + r, pq + u, 8 + y),
        (_, _, 2) => (pqr, 8 + u, 8 + y),
        _ => (8 + r, 8 + u, 8 + y),
    };
    100 * a + 10 * b + c
}

impl<const B: usize, const L: usize> Model<B, L> {
    /// The format with k storage bits.
    pub(super) fn new(k: usize) -> Self {
        let digits: Vec<u16> = (0..1024).map(declet).collect();
        // A redundant declet has a nonzero bit that the canonical one lacks.
        let mut declets = vec![0; 1000];
        for (d, n) in (0..1024).zip(&digits).rev() {
            declets[usize::from(*n)] = d;
        }
        let ten = Uint::from(10);
        let tens = core::iter::successors(Some(Uint::from(1)), |x: &Uint<B, L>| x.checked_mul(ten));
        let (tens, p) = (tens.collect::<Vec<_>>(), 9 * k as i64 / 32 - 2);
        assert!(tens.len() as i64 > 4 * p);
        Self {
            k,
            p,
            emax: 3 << (k / 16 + 3),
            tens,
            digits,
            declets,
        }
    }

    /// Smallest adjusted exponent of a normal number.
    pub(super) fn emin(&self) -> i64 {
        1 - self.emax
    }

    /// Smallest exponent of a coefficient.
    pub(super) fn etiny(&self) -> i64 {
        self.emin() - (self.p - 1)
    }

    /// Largest exponent of a coefficient.
    pub(super) fn etop(&self) -> i64 {
        self.emax - (self.p - 1)
    }

    /// A power of ten.
    pub(super) fn ten(&self, n: i64) -> Uint<B, L> {
        self.tens[usize::try_from(n).unwrap()]
    }

    /// Largest coefficient.
    pub(super) fn nines(&self) -> U256 {
        U256::from(self.ten(self.p) - Uint::from(1))
    }

    /// Number of decimal digits, none for zero.
    fn len(&self, x: &Uint<B, L>) -> i64 {
        // The estimate from the bit length is never too large.
        let mut n = (x.bit_len() * 1233) >> 12;
        while self.tens.get(n).is_some_and(|ten| x >= ten) {
            n += 1;
        }
        n as i64
    }

    /// Exponent of the leading digit of a nonzero number.
    fn adjusted(&self, x: &Exact<B, L>) -> i64 {
        x.exp + self.len(&x.coeff) - 1
    }

    /// Trailing significand bits, which hold the declets of DPD.
    fn trailing(&self) -> usize {
        15 * self.k / 16 - 10
    }

    /// Bits of the combination field beyond its first five.
    fn continuation(&self) -> usize {
        self.k / 16 + 4
    }

    /// Read a word. A coefficient or payload with too many digits is zero.
    pub(super) fn decode(&self, word: U256, dpd: bool) -> Number {
        let (t, w) = (self.trailing(), self.continuation());
        let low = |n: usize| (1u64 << n) - 1;
        let head = (word >> t).as_limbs()[0];
        let neg = head >> (w + 5) & 1 != 0;
        let g = head & low(w + 5);
        let tail = word & ((U256::from(1) << t) - U256::from(1));
        // Both encodings start with the same two cases.
        let first = g >> w;
        if first == 30 {
            return Number::Infinite { neg };
        }
        let long = first >> 3 == 3;
        let (mut coeff, biased) = if dpd {
            let (top, lead) = if long {
                (first >> 1 & 3, 8 + (first & 1))
            } else {
                (first >> 3, first & 7)
            };
            let lead = if first == 31 { 0 } else { lead };
            (self.undensify(lead, tail), top << w | g & low(w))
        } else {
            let (lead, biased) = if long {
                (8 + (g & 1), g >> 1 & low(w + 2))
            } else {
                (g & 7, g >> 3)
            };
            let lead = if first == 31 { 0 } else { lead };
            (U256::from(lead) << t | tail, biased)
        };
        let most = if first == 31 { self.p - 1 } else { self.p };
        if coeff >= U256::from(self.ten(most)) {
            coeff = U256::ZERO;
        }
        if first == 31 {
            return Number::Nan {
                neg,
                signaling: g >> (w - 1) & 1 != 0,
                payload: coeff,
            };
        }
        let exp = biased as i64 + self.etiny();
        Number::Finite { neg, coeff, exp }
    }

    /// Read the declets below a leading digit.
    fn undensify(&self, lead: u64, tail: U256) -> U256 {
        (0..self.trailing() / 10)
            .rev()
            .fold(U256::from(lead), |m, i| {
                let d = (tail >> (10 * i)).as_limbs()[0] % 1024;
                m * U256::from(1000) + U256::from(self.digits[d as usize])
            })
    }

    /// Write a canonical word.
    pub(super) fn encode(&self, x: Number, dpd: bool) -> U256 {
        let (t, w) = (self.trailing(), self.continuation());
        // Split a coefficient into the leading digit or bits and the tail.
        let split = |m: U256| {
            if !dpd {
                return (
                    (m >> t).as_limbs()[0],
                    m & ((U256::from(1) << t) - U256::from(1)),
                );
            }
            let (mut rest, mut tail) = (m, U256::ZERO);
            for i in 0..t / 10 {
                let (q, d) = rest.div_rem(U256::from(1000));
                tail |= U256::from(self.declets[d.as_limbs()[0] as usize]) << (10 * i);
                rest = q;
            }
            (rest.as_limbs()[0], tail)
        };
        let (neg, g, tail) = match x {
            Number::Infinite { neg } => (neg, 30 << w, U256::ZERO),
            Number::Nan {
                neg,
                signaling,
                payload,
            } => {
                assert!(payload < U256::from(self.ten(self.p - 1)));
                let (_, tail) = split(payload);
                (neg, 31 << w | u64::from(signaling) << (w - 1), tail)
            }
            Number::Finite { neg, coeff, exp } => {
                assert!(coeff <= self.nines() && (self.etiny()..=self.etop()).contains(&exp));
                let (lead, tail) = split(coeff);
                let e = (exp - self.etiny()) as u64;
                let (top, low) = (e >> w, e & ((1 << w) - 1));
                let g = match (dpd, lead < 8) {
                    (true, true) => (top << 3 | lead) << w | low,
                    (true, false) => (24 | top << 1 | (lead - 8)) << w | low,
                    (false, true) => e << 3 | lead,
                    (false, false) => 3 << (w + 3) | e << 1 | (lead - 8),
                };
                (neg, g, tail)
            }
        };
        U256::from(u64::from(neg) << (w + 5) | g) << t | tail
    }

    /// Read a word of this width.
    pub(super) fn read<W: Word>(&self, x: W) -> Number {
        self.decode(x.raw(), W::DPD)
    }

    /// Write a word of this width.
    pub(super) fn write<W: Word>(&self, x: Number) -> W {
        W::from_raw(self.encode(x, W::DPD))
    }

    /// The word and the conditions to expect from an operation on W.
    pub(super) fn expect<W: Word>(&self, (z, flags): Answer) -> (U256, Status) {
        (self.encode(z, W::DPD), flags)
    }

    fn exact(&self, neg: bool, coeff: U256, exp: i64) -> Exact<B, L> {
        Exact {
            neg,
            coeff: Uint::from(coeff),
            exp,
            tail: false,
        }
    }

    /// An operand that is not a NaN.
    fn term(&self, x: Number) -> Term<B, L> {
        match x {
            Number::Finite { neg, coeff, exp } => Term::Finite(self.exact(neg, coeff, exp)),
            Number::Infinite { neg } => Term::Infinite(neg),
            Number::Nan { .. } => panic!("the caller handles diagnostics"),
        }
    }

    /// Overflow gives an infinity, unless the mode rounds toward zero.
    fn overflow(&self, neg: bool, r: Rounding) -> Answer {
        let finite = match r {
            Rounding::Down | Rounding::ZeroFiveUp => true,
            Rounding::Ceiling => neg,
            Rounding::Floor => !neg,
            Rounding::Up
            | Rounding::HalfUp
            | Rounding::HalfDown
            | Rounding::HalfCeiling
            | Rounding::HalfFloor
            | Rounding::HalfEven => false,
        };
        let z = if finite {
            Number::finite(neg, self.nines(), self.etop())
        } else {
            Number::Infinite { neg }
        };
        (z, Status::OVERFLOW | Status::INEXACT | Status::ROUNDED)
    }

    /// A zero keeps its exponent if the format has it.
    fn zero(&self, neg: bool, exp: i64) -> Answer {
        let nearest = exp.max(self.etiny()).min(self.etop());
        let flags = if nearest == exp {
            Status::EMPTY
        } else {
            Status::CLAMPED
        };
        (Number::finite(neg, U256::ZERO, nearest), flags)
    }

    /// The part of a nonzero number in units of 10^e, and how the rest
    /// compares with half a unit if there is any.
    fn split(&self, x: &Exact<B, L>, e: i64) -> (Uint<B, L>, Option<Ordering>) {
        let cut = e - x.exp;
        if cut <= 0 {
            assert!(!x.tail);
            return (x.coeff * self.ten(-cut), None);
        }
        if cut > self.len(&x.coeff) {
            // Below a tenth of a unit.
            return (Uint::ZERO, Some(Ordering::Less));
        }
        let unit = self.ten(cut);
        let (kept, rest) = x.coeff.div_rem(unit);
        if rest.is_zero() && !x.tail {
            return (kept, None);
        }
        // The unit is even, so that a tail cannot complete a half.
        let order = match rest.cmp(&(unit - rest)) {
            Ordering::Equal if x.tail => Ordering::Greater,
            order => order,
        };
        (kept, Some(order))
    }

    /// Round once. An exact result takes the exponent closest to the ideal
    /// one that the precision and Etiny allow.
    pub(super) fn finish(&self, x: Exact<B, L>, ideal: i64, r: Rounding) -> Answer {
        if x.coeff.is_zero() {
            assert!(!x.tail);
            return self.zero(x.neg, ideal);
        }
        let adjusted = self.adjusted(&x);
        if adjusted > self.emax {
            return self.overflow(x.neg, r);
        }
        let finest = (adjusted - (self.p - 1)).max(self.etiny());
        let mut flags = Status::EMPTY;
        if adjusted < self.emin() {
            // Tininess is detected before rounding.
            flags |= Status::SUBNORMAL;
        }
        // Without a tail the coefficient needs no finer unit than its own.
        let mut e = if x.tail {
            finest
        } else {
            finest.max(ideal.min(x.exp))
        };
        let (mut kept, discarded) = self.split(&x, e);
        if let Some(order) = discarded {
            flags |= Status::INEXACT | Status::ROUNDED;
            if adjusted < self.emin() {
                flags |= Status::UNDERFLOW;
            }
            let last = (kept % Uint::from(10)).as_limbs()[0];
            if increments(x.neg, last, order, r) {
                kept += Uint::from(1);
            }
            if kept == self.ten(self.p) {
                kept = self.ten(self.p - 1);
                e += 1;
            }
            if kept.is_zero() {
                flags |= Status::CLAMPED;
            } else if e + self.len(&kept) - 1 > self.emax {
                return self.overflow(x.neg, r);
            }
        } else {
            while e < ideal {
                let (q, digit) = kept.div_rem(Uint::from(10));
                if !digit.is_zero() {
                    break;
                }
                (kept, e) = (q, e + 1);
            }
            if ideal < finest {
                // Only zeros were discarded.
                flags |= Status::ROUNDED;
            }
        }
        if e > self.etop() {
            // The word stores no larger exponent. Append zeros instead.
            kept *= self.ten(e - self.etop());
            e = self.etop();
            flags |= Status::CLAMPED;
        }
        (Number::finite(x.neg, U256::from(kept), e), flags)
    }

    /// Add two numbers and round once.
    ///
    /// Suppose that |y| < 10^k and that x is a multiple of 10^k, where k is
    /// also at most P + 1 below the leading digit of x. The sum has its
    /// leading digit at most one place lower, so that every representable
    /// number near it, and every midpoint between two of them, is a multiple
    /// of 10^k as well. The sum lies strictly between two such multiples.
    /// Replacing y by a tenth of 10^k with the same sign therefore changes
    /// neither the result nor its conditions.
    ///
    /// Any other pair has aligned coefficients of at most 4 P digits.
    fn sum(&self, x: Term<B, L>, y: Term<B, L>, r: Rounding) -> Answer {
        let (mut x, mut y) = match (x, y) {
            (Term::Finite(x), Term::Finite(y)) => (x, y),
            (Term::Infinite(a), Term::Infinite(b)) if a != b => return invalid(Status::EMPTY),
            (Term::Infinite(neg), _) | (_, Term::Infinite(neg)) => {
                return (Number::Infinite { neg }, Status::EMPTY);
            }
        };
        let ideal = x.exp.min(y.exp);
        let floor = r == Rounding::Floor;
        match (x.coeff.is_zero(), y.coeff.is_zero()) {
            (true, true) => {
                let neg = if x.neg == y.neg { x.neg } else { floor };
                return self.zero(neg, ideal);
            }
            (true, false) => return self.finish(y, ideal, r),
            (false, true) => return self.finish(x, ideal, r),
            (false, false) => {}
        }
        if self.adjusted(&x) < self.adjusted(&y) {
            (x, y) = (y, x);
        }
        let k = x.exp.min(self.adjusted(&x) - self.p - 1);
        if self.adjusted(&y) < k {
            (y.coeff, y.exp) = (Uint::from(1), k - 1);
        }
        let exp = x.exp.min(y.exp);
        let (a, b) = (
            x.coeff * self.ten(x.exp - exp),
            y.coeff * self.ten(y.exp - exp),
        );
        let (neg, coeff) = if x.neg == y.neg {
            (x.neg, a + b)
        } else {
            match a.cmp(&b) {
                Ordering::Greater => (x.neg, a - b),
                Ordering::Less => (y.neg, b - a),
                Ordering::Equal => (floor, Uint::ZERO),
            }
        };
        let tail = false;
        self.finish(
            Exact {
                neg,
                coeff,
                exp,
                tail,
            },
            ideal,
            r,
        )
    }

    /// Multiply two operands that are not NaNs, unless they are a zero and
    /// an infinity.
    fn product(&self, x: Term<B, L>, y: Term<B, L>) -> Option<Term<B, L>> {
        Some(match (x, y) {
            (Term::Finite(x), Term::Finite(y)) => Term::Finite(Exact {
                neg: x.neg != y.neg,
                coeff: x.coeff * y.coeff,
                exp: x.exp + y.exp,
                tail: false,
            }),
            (Term::Infinite(a), Term::Infinite(b)) => Term::Infinite(a != b),
            (Term::Infinite(neg), Term::Finite(x)) | (Term::Finite(x), Term::Infinite(neg)) => {
                if x.coeff.is_zero() {
                    return None;
                }
                Term::Infinite(neg != x.neg)
            }
        })
    }

    /// Whether a zero meets an infinity.
    fn undefined(&self, a: Number, b: Number) -> bool {
        let zero = |x| matches!(x, Number::Finite { coeff, .. } if coeff.is_zero());
        let infinite = |x| matches!(x, Number::Infinite { .. });
        zero(a) && infinite(b) || infinite(a) && zero(b)
    }

    /// Compute a + b, or a - b.
    pub(super) fn add(&self, a: Number, b: Number, subtract: bool, r: Rounding) -> Answer {
        diagnostic(&[a, b])
            .unwrap_or_else(|| self.sum(self.term(a), self.term(b).negated_if(subtract), r))
    }

    /// Compute a × b.
    pub(super) fn multiply(&self, a: Number, b: Number, r: Rounding) -> Answer {
        if let Some(z) = diagnostic(&[a, b]) {
            return z;
        }
        match self.product(self.term(a), self.term(b)) {
            Some(Term::Finite(z)) => self.finish(z, z.exp, r),
            Some(Term::Infinite(neg)) => (Number::Infinite { neg }, Status::EMPTY),
            None => invalid(Status::EMPTY),
        }
    }

    /// Compute a × b + c.
    pub(super) fn fused(&self, a: Number, b: Number, c: Number, r: Rounding) -> Answer {
        if self.undefined(a, b) {
            return invalid(Status::EMPTY);
        }
        if let Some(z) = diagnostic(&[a, b, c]) {
            return z;
        }
        let product = self.product(self.term(a), self.term(b)).unwrap();
        self.sum(product, self.term(c), r)
    }

    /// Compute a × b + c × d, or a × b - c × d.
    pub(super) fn products(
        &self,
        [a, b, c, d]: [Number; 4],
        subtract: bool,
        r: Rounding,
    ) -> Answer {
        if self.undefined(a, b) || self.undefined(c, d) {
            return invalid(Status::EMPTY);
        }
        if let Some(z) = diagnostic(&[a, b, c, d]) {
            return z;
        }
        let x = self.product(self.term(a), self.term(b)).unwrap();
        let y = self.product(self.term(c), self.term(d)).unwrap();
        self.sum(x, y.negated_if(subtract), r)
    }

    /// Order two nonzero or zero magnitudes.
    fn magnitudes(&self, x: &Exact<B, L>, y: &Exact<B, L>) -> Ordering {
        match (x.coeff.is_zero(), y.coeff.is_zero()) {
            (false, false) => {}
            (a, b) => return b.cmp(&a),
        }
        // With the same leading place, no aligned coefficient is longer than
        // the longer operand.
        self.adjusted(x).cmp(&self.adjusted(y)).then_with(|| {
            let e = x.exp.min(y.exp);
            let align = |v: &Exact<B, L>| v.coeff * self.ten(v.exp - e);
            align(x).cmp(&align(y))
        })
    }

    /// Order two numbers by value.
    fn order(&self, x: Term<B, L>, y: Term<B, L>) -> Ordering {
        let class = |v: &Term<B, L>| match v {
            Term::Infinite(neg) => {
                if *neg {
                    -2
                } else {
                    2
                }
            }
            Term::Finite(v) if v.coeff.is_zero() => 0,
            Term::Finite(v) => {
                if v.neg {
                    -1
                } else {
                    1
                }
            }
        };
        class(&x).cmp(&class(&y)).then_with(|| match (x, y) {
            (Term::Finite(x), Term::Finite(y)) if x.neg => self.magnitudes(&y, &x),
            (Term::Finite(x), Term::Finite(y)) => self.magnitudes(&x, &y),
            _ => Ordering::Equal,
        })
    }

    /// Order two numbers by value, if neither is a NaN.
    pub(super) fn compare(&self, a: Number, b: Number) -> Option<Ordering> {
        if diagnostic(&[a, b]).is_some() {
            return None;
        }
        Some(self.order(self.term(a), self.term(b)))
    }

    /// Order a × b and c × d by value, if both have one.
    pub(super) fn compare_products(&self, [a, b, c, d]: [Number; 4]) -> Option<Ordering> {
        if diagnostic(&[a, b, c, d]).is_some() {
            return None;
        }
        let x = self.product(self.term(a), self.term(b))?;
        let y = self.product(self.term(c), self.term(d))?;
        Some(self.order(x, y))
    }

    /// Order two representations. Equal positive numbers are in the order of
    /// their exponents. Signaling NaNs follow infinity, then come quiet ones,
    /// each kind by its payload. Every negative word precedes every positive
    /// one, in the reverse order.
    pub(super) fn total_order(&self, a: Number, b: Number) -> Ordering {
        // The sign, the class and the payload.
        let key = |x| match x {
            Number::Finite { neg, .. } => (neg, 0, U256::ZERO),
            Number::Infinite { neg } => (neg, 1, U256::ZERO),
            Number::Nan {
                neg,
                signaling,
                payload,
            } => (neg, if signaling { 2 } else { 3 }, payload),
        };
        let ((m, i, x), (n, j, y)) = (key(a), key(b));
        if m != n {
            return n.cmp(&m);
        }
        let z = (i, x).cmp(&(j, y)).then_with(|| {
            let (Term::Finite(x), Term::Finite(y)) = (
                match a {
                    Number::Finite { .. } => self.term(a),
                    _ => return Ordering::Equal,
                },
                self.term(b),
            ) else {
                return Ordering::Equal;
            };
            self.magnitudes(&x, &y).then(x.exp.cmp(&y.exp))
        });
        if m { z.reverse() } else { z }
    }

    /// Compute a / b. An exact quotient has the difference of the exponents
    /// if possible.
    pub(super) fn divide(&self, a: Number, b: Number, r: Rounding) -> Answer {
        if let Some(z) = diagnostic(&[a, b]) {
            return z;
        }
        let (x, y) = match (self.term(a), self.term(b)) {
            (Term::Infinite(_), Term::Infinite(_)) => return invalid(Status::EMPTY),
            (Term::Infinite(neg), Term::Finite(y)) => {
                return (Number::Infinite { neg: neg != y.neg }, Status::EMPTY);
            }
            (Term::Finite(x), Term::Infinite(neg)) => {
                let z = Number::finite(x.neg != neg, U256::ZERO, self.etiny());
                return (z, Status::CLAMPED);
            }
            (Term::Finite(x), Term::Finite(y)) => (x, y),
        };
        let neg = x.neg != y.neg;
        if y.coeff.is_zero() {
            if x.coeff.is_zero() {
                return invalid(Status::DIVISION_UNDEFINED);
            }
            return (Number::Infinite { neg }, Status::DIVISION_BY_ZERO);
        }
        let ideal = x.exp - y.exp;
        // At least P + 2 digits precede a tail.
        let places = (self.p + 2 + self.len(&y.coeff) - self.len(&x.coeff)).max(0);
        let (coeff, rest) = (x.coeff * self.ten(places)).div_rem(y.coeff);
        let z = Exact {
            neg,
            coeff,
            exp: ideal - places,
            tail: !rest.is_zero(),
        };
        self.finish(z, ideal, r)
    }

    /// Remainder of a division truncated to an integer, which must fit the
    /// precision. The remainder has the sign of the dividend.
    pub(super) fn remainder(&self, a: Number, b: Number, r: Rounding) -> Answer {
        if let Some(z) = diagnostic(&[a, b]) {
            return z;
        }
        let (x, y) = match (self.term(a), self.term(b)) {
            (Term::Infinite(_), _) => return invalid(Status::EMPTY),
            (Term::Finite(x), Term::Infinite(_)) => return self.finish(x, x.exp, r),
            (Term::Finite(x), Term::Finite(y)) => (x, y),
        };
        if y.coeff.is_zero() {
            return invalid(if x.coeff.is_zero() {
                Status::DIVISION_UNDEFINED
            } else {
                Status::EMPTY
            });
        }
        let exp = x.exp.min(y.exp);
        if x.coeff.is_zero() {
            return self.zero(x.neg, exp);
        }
        let ahead = self.adjusted(&x) - self.adjusted(&y);
        if ahead < 0 {
            return self.finish(x, exp, r);
        }
        // Beyond this the quotient exceeds 10^P.
        if ahead > self.p {
            return invalid(Status::DIVISION_IMPOSSIBLE);
        }
        let align = |v: &Exact<B, L>| v.coeff * self.ten(v.exp - exp);
        let (q, coeff) = align(&x).div_rem(align(&y));
        if q >= self.ten(self.p) {
            return invalid(Status::DIVISION_IMPOSSIBLE);
        }
        self.finish(Exact { coeff, exp, ..x }, exp, r)
    }

    /// Largest integer whose square is not above n.
    fn root(&self, n: Uint<B, L>) -> Uint<B, L> {
        // Newton's method from above decreases until it reaches the root.
        let mut x = Uint::from(1) << n.bit_len().div_ceil(2);
        loop {
            let next: Uint<B, L> = (x + n / x) >> 1usize;
            if next >= x {
                break;
            }
            x = next;
        }
        assert!(x * x <= n && n - x * x <= x + x);
        x
    }

    /// Square root. An exact root has half the exponent, rounded down, if
    /// possible.
    pub(super) fn sqrt(&self, a: Number, r: Rounding) -> Answer {
        if let Some(z) = diagnostic(&[a]) {
            return z;
        }
        let x = match self.term(a) {
            Term::Infinite(false) => return (a, Status::EMPTY),
            Term::Infinite(true) => return invalid(Status::EMPTY),
            Term::Finite(x) => x,
        };
        let ideal = x.exp.div_euclid(2);
        if x.coeff.is_zero() {
            return self.zero(x.neg, ideal);
        }
        if x.neg {
            return invalid(Status::EMPTY);
        }
        // An even exponent and at least P + 2 digits before a tail.
        let mut places = 2 * self.p + 3 - self.len(&x.coeff);
        places += (x.exp - places).rem_euclid(2);
        let n = x.coeff * self.ten(places);
        let coeff = self.root(n);
        let z = Exact {
            neg: false,
            coeff,
            exp: (x.exp - places) / 2,
            tail: coeff * coeff != n,
        };
        self.finish(z, ideal, r)
    }

    /// Round to a number of fractional places. The exponent can exceed the
    /// largest stored one up to Emax. A subnormal result raises Subnormal
    /// but never Underflow.
    pub(super) fn quantize(&self, a: Number, scale: i64, r: Rounding) -> Answer {
        if let Some(z) = diagnostic(&[a]) {
            return z;
        }
        let e = scale.saturating_neg();
        let Term::Finite(x) = self.term(a) else {
            return invalid(Status::EMPTY);
        };
        if e < self.etiny() || e > self.emax {
            return invalid(Status::EMPTY);
        }
        if x.coeff.is_zero() {
            return self.zero(x.neg, e);
        }
        if self.adjusted(&x) - e >= self.p {
            return invalid(Status::EMPTY);
        }
        let mut flags = Status::EMPTY;
        if e > x.exp {
            flags |= Status::ROUNDED;
        }
        let (mut kept, discarded) = self.split(&x, e);
        if let Some(order) = discarded {
            flags |= Status::INEXACT;
            let last = (kept % Uint::from(10)).as_limbs()[0];
            if increments(x.neg, last, order, r) {
                kept += Uint::from(1);
            }
        }
        let mut exp = e;
        if !kept.is_zero() {
            let adjusted = e + self.len(&kept) - 1;
            if adjusted > self.emax {
                return invalid(Status::EMPTY);
            }
            if adjusted < self.emin() {
                flags |= Status::SUBNORMAL;
            }
        }
        if e > self.etop() {
            kept *= self.ten(e - self.etop());
            exp = self.etop();
            flags |= Status::CLAMPED;
        }
        (Number::finite(x.neg, U256::from(kept), exp), flags)
    }

    /// Round to an integer. An infinity and an integer with a nonnegative
    /// exponent do not change.
    pub(super) fn integral(&self, a: Number, r: Rounding) -> Answer {
        match a {
            Number::Infinite { .. } => (a, Status::EMPTY),
            Number::Finite { exp, .. } if exp >= 0 => (a, Status::EMPTY),
            _ => self.quantize(a, 0, r),
        }
    }

    /// Multiply by a power of ten.
    pub(super) fn scaleb(&self, a: Number, power: i64, r: Rounding) -> Answer {
        if let Some(z) = diagnostic(&[a]) {
            return z;
        }
        match self.term(a) {
            Term::Infinite(_) => (a, Status::EMPTY),
            Term::Finite(x) => {
                let exp = x.exp + power;
                self.finish(Exact { exp, ..x }, exp, r)
            }
        }
    }

    /// The next number toward an infinity: the operand plus or minus a
    /// smaller amount than any number of the format, rounded in that
    /// direction. A signaling NaN becomes quiet.
    pub(super) fn neighbor(&self, a: Number, down: bool) -> Number {
        if let Some((z, _)) = diagnostic(&[a]) {
            return z;
        }
        let x = match self.term(a) {
            Term::Infinite(neg) if neg == down => return a,
            Term::Infinite(neg) => return Number::finite(neg, self.nines(), self.etop()),
            Term::Finite(x) => x,
        };
        if x.coeff.is_zero() {
            return Number::finite(down, U256::from(1), self.etiny());
        }
        // The rounding always discards at least the last two digits and the
        // tail.
        let places = self.p + 2;
        let coeff = x.coeff * self.ten(places);
        let away = x.neg == down;
        let z = Exact {
            coeff: if away { coeff } else { coeff - Uint::from(1) },
            exp: x.exp - places,
            tail: true,
            ..x
        };
        let mode = if away { Rounding::Up } else { Rounding::Down };
        self.finish(z, x.exp, mode).0
    }

    /// The next number toward another. An equal one gives its sign.
    pub(super) fn toward(&self, a: Number, b: Number) -> Number {
        if let Some((z, _)) = diagnostic(&[a, b]) {
            return z;
        }
        match (self.order(self.term(a), self.term(b)), a, b) {
            (Ordering::Equal, Number::Finite { coeff, exp, .. }, Number::Finite { neg, .. }) => {
                Number::Finite { neg, coeff, exp }
            }
            (Ordering::Equal, ..) => a,
            (order, ..) => self.neighbor(a, order == Ordering::Greater),
        }
    }
}

/// The raw words of the public types.
pub(super) trait Word: Copy {
    /// Whether the word holds declets.
    const DPD: bool;
    /// The model of the format.
    type Model;
    /// Prepare the model of the format.
    fn model() -> Self::Model;
    /// The bits, extended with zeros.
    fn raw(self) -> U256;
    /// Drop the zeros again.
    fn from_raw(bits: U256) -> Self;
}

macro_rules! words {
    ($($k:literal $b:literal $l:literal: $bid:ident $dpd:ident $widen:expr, $narrow:expr;)+) => {$(
        words!(impl $bid false $k $b $l $widen, $narrow);
        words!(impl $dpd true $k $b $l $widen, $narrow);
    )+};
    (impl $t:ident $dpd:literal $k:literal $b:literal $l:literal $widen:expr, $narrow:expr) => {
        impl Word for $t {
            const DPD: bool = $dpd;
            type Model = Model<$b, $l>;
            fn model() -> Self::Model {
                Model::new($k)
            }
            fn raw(self) -> U256 {
                $widen(self.to_bits())
            }
            fn from_raw(bits: U256) -> Self {
                Self::from_bits($narrow(bits))
            }
        }
    };
}
words! {
    32 256 4: Bid32 Dpd32 U256::from, |x: U256| x.to::<u32>();
    64 256 4: Bid64 Dpd64 U256::from, |x: U256| x.to::<u64>();
    96 512 8: Bid96 Dpd96
        |x: Bits96| U256::from(x.to_u128()),
        |x: U256| Bits96::try_from(x.to::<u128>()).unwrap();
    128 512 8: Bid128 Dpd128 U256::from, |x: U256| x.to::<u128>();
    256 1024 16: Bid256 Dpd256 |x| x, |x| x;
}
