//! Check the production rounding code with a symbolic summary of the
//! coefficient. A cut can only be requested at the specified quantum.
use core::cmp::Ordering;

use vstd::prelude::{SpecAdd, SpecOrd, SpecSub, verus_spec, verus_verify};

#[path = "../src/dpd/encoding.rs"]
mod dpd;
#[path = "../src/interchange/encoding.rs"]
mod encoding;
#[path = "../src/interchange/rounding.rs"]
mod rounding;
#[path = "../src/status.rs"]
mod status;

use status::Status;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[verus_verify]
enum Kind {
    Finite,
    Infinite,
    Quiet,
    Signaling,
}

mod bounded {
    pub(super) use super::Value;
}

#[path = "../src/errors.rs"]
mod errors;
#[path = "../src/midpoint.rs"]
mod midpoint;
#[path = "../src/bounded/scaled.rs"]
mod scaled;

use errors::ConversionError;
use midpoint::Rounding;

/// Each instance represents one input at the specified precision or scale.
/// None represents a quotient strictly larger than u128::MAX.
#[derive(Clone, Copy)]
#[verus_verify]
struct Value {
    neg: bool,
    e: i64,
    zero: bool,
    digits: i64,
    shift: i64,
    quotient: Option<u128>,
    lost: bool,
    half: Ordering,
}

impl Value {
    #[verus_spec(a =>
        requires 1 <= self.digits <= 155, self.e <= i64::MAX - 155,
        ensures a == self.e + self.digits - 1,
    )]
    fn adjusted(self) -> i64 {
        self.e + self.digits - 1
    }

    #[verus_spec(z =>
        requires n == self.shift, self.quotient.is_some(),
        ensures Some(z.0) == self.quotient, z.1 == self.lost, z.2 == self.half,
    )]
    fn cut_significand(self, n: i64) -> (u128, bool, Ordering) {
        let _ = n;
        (self.quotient.unwrap(), self.lost, self.half)
    }

    #[verus_spec(z => ensures z == self.zero)]
    fn exact_zero(self) -> bool {
        self.zero
    }

    #[verus_spec(z =>
        requires n == self.shift,
        ensures z == (self.quotient, self.lost, self.half),
    )]
    fn cut_word(self, n: i64) -> (Option<u128>, bool, Ordering) {
        let _ = n;
        (self.quotient, self.lost, self.half)
    }
}

mod contract {
    use vstd::{
        arithmetic::{
            div_mod::{lemma_div_non_zero, lemma_div_pos_is_pos, lemma_multiply_divide_lt},
            mul::lemma_mul_increases,
            power::{lemma_pow_adds, lemma_pow_increases, lemma_pow_positive, lemma_pow0, pow},
        },
        prelude::{
            SpecAdd, SpecBitOr, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecNeg,
            SpecOrd, SpecShl, SpecSub, int, nat, verus,
        },
    };

    use super::{
        ConversionError, Kind, Ordering, Rounding, Status, Value,
        encoding::{Decoded, Format},
    };

    verus! {
        // Give a witness for the abstract cut used by the two method contracts.
        // m is the coefficient before rounding. The independent Lean cut lemma
        // explains why knowing only the presence of a lower fraction suffices.
        spec fn summary(m: int, tail: bool, neg: bool, e: i64, digits: i64, n: i64) -> Value {
            let d = pow(10, n as nat);
            let q = m / d;
            let r = m % d;
            Value {
                e, digits, neg, zero: m == 0 && !tail, shift: n,
                quotient: if q > u128::MAX { None } else { Some(q as u128) },
                lost: r != 0 || tail,
                half: if 2*r < d { Ordering::Less }
                      else if 2*r == d && !tail { Ordering::Equal }
                      else { Ordering::Greater },
            }
        }

        // Show that choosing the specified quantum makes narrowing safe. No
        // assumption that the quotient fits a word or has a particular length.
        proof fn round_cut(f: Format, m: int, tail: bool, neg: bool, e: i64, digits: i64, n: i64)
            requires
                format(f),
                i64::MIN + 40 <= e <= i64::MAX - 155,
                1 <= digits <= 155,
                pow(10, (digits-1) as nat) <= m < pow(10, digits as nat),
                n == shift(f, summary(m, tail, neg, e, digits, n)),
                tail ==> n > 0,
            ensures
                round_input(f, summary(m, tail, neg, e, digits, n)),
                m / pow(10, n as nat) < pow(10, f.p as nat),
        {
            let d = pow(10, n as nat);
            let p = f.p as nat;
            assert(n >= 0);
            lemma_pow_positive(10, n as nat);
            power_bound(p);
            lemma_pow_increases(10, digits as nat, (n+p) as nat);
            lemma_pow_adds(10, n as nat, p);
            lemma_multiply_divide_lt(m, d, pow(10, p));
            lemma_pow_positive(10, (digits-1) as nat);
            lemma_div_pos_is_pos(m, d);
            if n == 0 {
                lemma_pow0(10);
                assert(m % 1 == 0);
            }
            if e + n != bottom(f) {
                assert(n < digits);
                lemma_pow_increases(10, n as nat, (digits-1) as nat);
                lemma_div_non_zero(m, d);
            }
        }

        // Justify the early range rejection even for exponents too large
        // for a machine power. Zero is handled before this check.
        proof fn scale_overflow(m: int, k: nat)
            requires m >= 1, k >= 39,
            ensures m * pow(10, k) > u128::MAX,
        {
            reveal(pow);
            assert(pow(10, 39) == 1000000000000000000000000000000000000000int) by (compute_only);
            lemma_pow_increases(10, 39, k);
            lemma_mul_increases(m, pow(10, k));
        }

        // For a nonzero scale input every quotient, including one too large
        // to narrow, is admissible. Positive shifts require explicit guards.
        proof fn scale_cut(m: int, tail: bool, neg: bool, e: i64, s: u8, n: i64)
            requires
                m >= 0,
                n == (if e + s >= 0 { 0int } else if e + s < -154 { 155int } else { -(e+s) }),
                tail ==> n > 0,
            ensures scale_input(summary(m, tail, neg, e, 1, n), s),
        {
            if n == 0 {
                lemma_pow0(10);
                assert(m % 1 == 0);
            }
        }

        // Independent bit positions, including the absence of all other bits.
        pub(super) open spec fn flags(clamped: bool, discarded: bool, lost: bool,
                                     tiny: bool, overflow: bool) -> u16 {
            ((if clamped { 1int } else { 0int }) +
             (if lost || overflow { 32int } else { 0int }) +
             (if overflow { 128int } else { 0int }) +
             (if discarded || lost || overflow { 256int } else { 0int }) +
             (if tiny { 512int } else { 0int }) +
             (if tiny && lost { 1024int } else { 0int })) as u16
        }

        pub(super) proof fn masks(c: bool, d: bool, l: bool, t: bool, o: bool)
            ensures
                ((if c { 1u16 << 0 } else { 0u16 }) |
                 (if d || l || o { 1u16 << 8 } else { 0u16 }) |
                 (if l || o { 1u16 << 5 } else { 0u16 }) |
                 (if t { 1u16 << 9 } else { 0u16 }) |
                 (if t && l { 1u16 << 10 } else { 0u16 }) |
                 (if o { 1u16 << 7 } else { 0u16 })) == flags(c, d, l, t, o),
        {
            assert(((if c { 1u16 << 0 } else { 0u16 }) |
                 (if d || l || o { 1u16 << 8 } else { 0u16 }) |
                 (if l || o { 1u16 << 5 } else { 0u16 }) |
                 (if t { 1u16 << 9 } else { 0u16 }) |
                 (if t && l { 1u16 << 10 } else { 0u16 }) |
                 (if o { 1u16 << 7 } else { 0u16 })) ==
                ((if c { 1u16 } else { 0u16 }) +
                 (if l || o { 32u16 } else { 0u16 }) +
                 (if o { 128u16 } else { 0u16 }) +
                 (if d || l || o { 256u16 } else { 0u16 }) +
                 (if t { 512u16 } else { 0u16 }) +
                 (if t && l { 1024u16 } else { 0u16 })) as u16) by(bit_vector);
        }

        pub(super) open spec fn bottom(f: Format) -> int {
            if f.p == 7 { -101 } else if f.p == 16 { -398 } else { -6176 }
        }

        pub(super) open spec fn top(f: Format) -> int {
            if f.p == 7 { 90 } else if f.p == 16 { 369 } else { 6111 }
        }

        pub(super) open spec fn shift(f: Format, v: Value) -> int {
            let excess = if v.digits > f.p { v.digits - f.p } else { 0int };
            if v.e + excess < bottom(f) { bottom(f) - v.e } else { excess }
        }

        pub(super) open spec fn round_input(f: Format, v: Value) -> bool {
            format(f) && (v.zero || (
                i64::MIN + 40 <= v.e <= i64::MAX - 155 &&
                1 <= v.digits <= 155 && v.shift == shift(f, v) &&
                (v.shift == 0 ==> !v.lost) &&
                match v.quotient {
                    None => false,
                    Some(q) => q < pow(10, f.p as nat) && (q == 0 ==> v.e + v.shift == bottom(f)),
                }
            ))
        }

        pub(super) open spec fn to_infinity(r: Rounding, neg: bool) -> bool {
            match r {
                Rounding::Down | Rounding::ZeroFiveUp => false,
                Rounding::Floor => neg,
                Rounding::Ceiling => !neg,
                _ => true,
            }
        }

        pub(super) open spec fn round_result(f: Format, v: Value, r: Rounding,
                                              z: (Decoded, Status)) -> bool {
            let (word, status) = z;
            let e = v.e as int;
            let lo = bottom(f);
            let hi = top(f);
            let p = f.p as int;
            let limit = pow(10, p as nat);
            word.neg == v.neg && (
                if v.zero {
                    let target = if e < lo { lo } else if e > hi { hi } else { e };
                    word.kind == Kind::Finite && word.coeff == 0 && word.exp == target &&
                    status.0 == (if lo <= e <= hi { 0u16 } else { 1u16 })
                } else {
                    let q = v.quotient.unwrap() as int;
                    let raw = q + if v.lost && increment(r, v.neg, q, v.half) { 1int } else { 0int };
                    let carry = raw >= limit;
                    let m = if carry { limit / 10 } else { raw };
                    let exp = e + shift(f, v) + if carry { 1int } else { 0int };
                    let tiny = e + v.digits < lo + p;
                    let coeff = if exp > hi { m * pow(10, (exp-hi) as nat) } else { m };
                    let overflow = exp >= hi + p || coeff >= limit;
                    let clamp = !overflow && (exp > hi || raw == 0);
                    status.0 == flags(clamp, shift(f,v) > 0, v.lost, tiny, overflow) &&
                    if overflow {
                        if to_infinity(r, v.neg) {
                            word.kind == Kind::Infinite && word.coeff == 0 && word.exp == 0
                        } else {
                            word.kind == Kind::Finite && word.coeff == limit-1 && word.exp == hi
                        }
                    } else {
                        word.kind == Kind::Finite && word.coeff == coeff && word.coeff < limit &&
                        word.exp == (if exp > hi { hi } else { exp }) && lo <= word.exp <= hi
                    }
                }
            )
        }

        pub(super) open spec fn format(f: Format) -> bool {
            (f.p == 7 && f.emax == 96) || (f.p == 16 && f.emax == 384) ||
            (f.p == 34 && f.emax == 6144)
        }

        pub(super) proof fn power_bound(n: nat)
            requires n <= 38,
            ensures 0 < pow(10, n) <= u128::MAX, n > 0 ==> pow(10, n) >= 10,
        {
            lemma_pow_positive(10, n);
            if n > 0 { lemma_pow_increases(10, 1, n); }
            lemma_pow_increases(10, n, 38);
            reveal(pow);
            assert(pow(10, 38) == 100000000000000000000000000000000000000int) by (compute_only);
        }

        pub(super) open spec fn increment(mode: Rounding, neg: bool, q: int, side: Ordering) -> bool {
            match mode {
                Rounding::HalfEven => side == Ordering::Greater || (side == Ordering::Equal && q % 2 == 1),
                Rounding::HalfUp => side != Ordering::Less,
                Rounding::HalfDown => side == Ordering::Greater,
                Rounding::Down => false,
                Rounding::Up => true,
                Rounding::Floor => neg,
                Rounding::Ceiling => !neg,
                Rounding::ZeroFiveUp => q % 5 == 0,
            }
        }

        pub(super) open spec fn scale_input(v: Value, s: u8) -> bool {
            let k = v.e as int + s as int;
            v.zero || k > 38 || (
                v.shift == (if k >= 0 { 0int } else if -k > 154 { 155int } else { -k }) &&
                (k >= 0 ==> !v.lost)
            )
        }

        pub(super) open spec fn fits(m: int, z: Result<u128, ConversionError>) -> bool {
            if m > u128::MAX { z == Err(ConversionError::Range) }
            else { z == Ok(m as u128) }
        }

        pub(super) open spec fn scale_result(v: Value, s: u8, mode: Option<Rounding>,
                                              z: Result<u128, ConversionError>) -> bool {
            let k = v.e as int + s as int;
            if v.zero { z == Ok(0u128) }
            else if k > 38 { z == Err(ConversionError::Range) }
            else {
                match v.quotient {
                    None => z == Err(ConversionError::Range),
                    Some(q) => {
                        if k > 0 { fits(q as int * pow(10, k as nat), z) }
                        else if !v.lost { z == Ok(q) }
                        else {
                            match mode {
                                None => z == Err(ConversionError::Inexact),
                                Some(r) => fits(q as int + if increment(r, v.neg, q as int, v.half)
                                                              { 1int } else { 0int }, z),
                            }
                        }
                    }
                }
            }
        }
    }
}
