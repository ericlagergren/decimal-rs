//! Check production rounding, including the wide decimal cut. Kani
//! checks the representation and the digit interval used here.
#![feature(proc_macro_hygiene)]
#[path = "../src/bounded/division.rs"]
mod division;
mod limb_math;
mod limb_align;
mod limb_cuts;
mod limb_decisions;
mod limb_loops;
mod limb_nearest;
mod limb_rounding;
#[path = "../src/limbs/align.rs"]
mod align;
#[path = "../src/limbs/nearest.rs"]
mod nearest;
#[path = "../src/limbs/cuts.rs"]
mod cuts;
#[path = "../src/limbs/decisions.rs"]
mod decisions;
#[path = "../src/limbs/tables.rs"]
mod tables;
mod limb_steps;
mod limb_sums;
#[path = "../src/limbs/long_division.rs"]
mod long_division;
#[path = "../src/limbs/product.rs"]
mod product;
#[path = "../src/limbs/steps.rs"]
mod steps;
#[path = "../src/limbs/sums.rs"]
mod sums;
#[path = "quotient.rs"]
mod quotient_math;
#[path = "terms.rs"]
mod term_math;
#[path = "../src/bounded/terms.rs"]
mod terms;
use encoding::Decoded;
#[path = "../src/bounded/accumulate.rs"]
mod accumulate;
#[path = "accumulate.rs"]
mod accumulate_math;
#[path = "../src/bounded/limbs.rs"]
mod wide_limbs;
/// Both modules of limbs under the name that the production files use.
mod limbs {
    pub(crate) use crate::{
        cuts::{
            Far, Reciprocal, digits, far, is_zero, powers, reciprocals, split, split_far, sub_pair,
        },
        decisions::increments,
        long_division::Divisor,
        product::mul_low,
        steps::{add, double, scale, sub, word},
        tables::{Limbs, Tables},
        wide_limbs::{cut, divide, expand, low, narrow},
    };
    pub(crate) type Pair<const N: usize> = ([u64; N], [u64; N]);
}
use core::cmp::Ordering;

use vstd::prelude::{verus_spec, verus_verify};
#[path = "../src/bounded/cut.rs"]
mod cut;

#[path = "../src/interchange/encoding.rs"]
mod encoding;
#[path = "../src/interchange/fast.rs"]
mod fast;
#[path = "fast.rs"]
mod fast_math;
#[path = "../src/interchange/terms.rs"]
mod interchange_terms;
mod dispatch;
#[path = "../src/interchange/divide.rs"]
mod divide;
mod narrow;
mod newton;
mod preferred;
#[path = "../src/interchange/reciprocal.rs"]
mod reciprocal;
mod reciprocal_math;
mod short_division;
#[path = "../src/interchange/kernel"]
mod kernel {
    #[path = "layout.rs"]
    mod layout;
    pub(crate) use layout::{K128, K256, K32, K64, K96, Layout};
}
#[path = "../src/interchange/finish"]
mod finish {
    #[path = "steps.rs"]
    pub(crate) mod steps;
}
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
    pub(super) mod compact {
        pub(crate) use crate::dispatch::compact_digits;
    }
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

/// Model just the U512 layout and the separately checked digit count.
/// Each constructed value carries a witness for the decimal interval.
#[derive(Clone, Copy)]
#[verus_verify]
struct Wide {
    a: [u64; 8],
    digits: i64,
}

impl Wide {
    #[verus_spec(z => ensures z == self.a)]
    const fn into_limbs(self) -> [u64; 8] {
        self.a
    }

    #[verus_spec(z => ensures z == (limb_math::high(self.a,0) == 0))]
    fn is_zero(self) -> bool {
        vstd::prelude::proof! { limb_math::bounds(self.a); }
        matches!(limbs::narrow(self.a), Some(0))
    }
}

#[verus_spec(z => ensures z == m.digits)]
const fn digits(m: Wide) -> i64 {
    m.digits
}

#[derive(Clone, Copy)]
#[verus_verify]
struct Value {
    neg: bool,
    e: i64,
    m: Wide,
    tail: bool,
}

/// Mathematical result of a single cut, used only in specifications.
#[verus_verify]
struct Summary {
    neg: bool,
    e: i64,
    zero: bool,
    digits: i64,
    shift: vstd::prelude::int,
    quotient: Option<u128>,
    lost: bool,
    half: Ordering,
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
        ConversionError, Kind, Ordering, Rounding, Status, Summary, Value,
        encoding::{Decoded, Format},
        limb_math::high,
    };

    verus! {
        // Specify the requested cut using unbounded Euclidean division.
        // m is the coefficient before rounding. The independent Lean cut lemma
        // explains why knowing only the presence of a lower fraction suffices.
        pub(super) open spec fn summary(m: int, tail: bool, neg: bool, e: i64, digits: i64, n: int) -> Summary {
            let d = pow(10, n as nat);
            let q = m / d;
            let r = m % d;
            Summary {
                e, digits, neg, zero: m == 0 && !tail, shift: n,
                quotient: if q > u128::MAX { None } else { Some(q as u128) },
                lost: r != 0 || tail,
                half: if 2*r < d { Ordering::Less }
                      else if 2*r == d && !tail { Ordering::Equal }
                      else { Ordering::Greater },
            }
        }

        pub(super) open spec fn round_view(f: Format, v: Value) -> Summary {
            let m = high(v.m.a,0);
            let x = summary(m,v.tail,v.neg,v.e,v.m.digits,0);
            summary(m,v.tail,v.neg,v.e,v.m.digits,shift(f,x))
        }

        pub(super) open spec fn round_input(f: Format, v: Value) -> bool {
            let m = high(v.m.a,0);
            let digits = v.m.digits;
            format(f) && ((m == 0 && !v.tail) || (
                i64::MIN + 40 <= v.e <= i64::MAX - 155 &&
                1 <= digits <= 155 &&
                pow(10, (digits-1) as nat) <= m < pow(10, digits as nat) &&
                (v.tail ==> round_view(f,v).shift > 0)
            ))
        }

        // Derive the bound needed for unchecked low-word extraction.
        pub(super) proof fn round_cut(f: Format, v: Value)
            requires round_input(f,v), !round_view(f,v).zero,
            ensures
                admissible(f, round_view(f,v)),
                high(v.m.a,0) / pow(10, round_view(f,v).shift as nat) <= u128::MAX,
        {
            let m = high(v.m.a,0);
            let e = v.e;
            let digits = v.m.digits;
            let n = round_view(f,v).shift;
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

        pub(super) proof fn scale_product(v: Value, s: i32)
            requires v.e + s >= 0, high(v.m.a,0) != 0,
            ensures
                pow(10,0) == 1,
                high(v.m.a,0) / pow(10,0) == high(v.m.a,0),
                high(v.m.a,0) % pow(10,0) == 0,
                high(v.m.a,0) > 0,
                v.e + s > 38 || high(v.m.a,0) > u128::MAX ==>
                    high(v.m.a,0) * pow(10,(v.e+s) as nat) > u128::MAX,
        {
            let m = high(v.m.a,0);
            let k = (v.e+s) as nat;
            super::limb_math::bounds(v.m.a);
            lemma_pow0(10);
            if k > 38 {
                scale_overflow(m,k);
            } else if m > u128::MAX {
                lemma_pow_positive(10,k);
                lemma_mul_increases(pow(10,k),m);
                vstd::arithmetic::mul::lemma_mul_is_commutative(pow(10,k),m);
            }
        }

        pub(super) open spec fn scale_view(v: Value, s: i32) -> Summary {
            let k = v.e as int + s as int;
            let n = if k >= 0 { 0int } else { -k };
            summary(high(v.m.a,0),v.tail,v.neg,v.e,v.m.digits,n)
        }

        // The unbounded shift can exceed 2^63. Connect the implementation's
        // cap to the actual requested power, including loss and tie handling.
        pub(super) proof fn scale_cut(v: Value, s: i32, n: i64)
            requires
                n == (if v.e + s >= 0 { 0int } else if v.e + s < -154 { 155int } else { -(v.e+s) }),
            ensures
                ({
                    let expected = scale_view(v,s);
                    let actual = summary(high(v.m.a,0),v.tail,v.neg,v.e,v.m.digits,n as int);
                    expected.quotient == actual.quotient &&
                    expected.lost == actual.lost && expected.half == actual.half
                }),
                n == 0 ==> scale_view(v,s).lost == v.tail,
        {
            if n == 155 {
                super::limb_math::beyond(v.m.a,155);
                super::limb_math::beyond(v.m.a,(-(v.e+s)) as nat);
            } else if n == 0 {
                lemma_pow0(10);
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
            if f.p == 7 { -101 } else if f.p == 16 { -398 } else if f.p == 25 { -1559 } else { -6176 }
        }

        pub(super) open spec fn top(f: Format) -> int {
            if f.p == 7 { 90 } else if f.p == 16 { 369 } else if f.p == 25 { 1512 } else { 6111 }
        }

        pub(super) open spec fn shift(f: Format, v: Summary) -> int {
            let excess = if v.digits > f.p { v.digits - f.p } else { 0int };
            if v.e + excess < bottom(f) { bottom(f) - v.e } else { excess }
        }

        pub(super) open spec fn admissible(f: Format, v: Summary) -> bool {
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
            finish(f,round_view(f,v),r,z)
        }

        // Both the wide kernel and the short paths use this same result relation.
        pub(super) open spec fn finish(f: Format, v: Summary, r: Rounding,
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
            (f.p == 25 && f.emax == 1536) || (f.p == 34 && f.emax == 6144)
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

        pub(super) open spec fn scale_input(v: Value, s: i32) -> bool {
            // A guard digit is only needed when rounding can affect the result.
            // A large requested scale can exhaust all digits of a quotient
            // that already exceeds the unsigned destination.
            let k = v.e as int + s as int;
            let m = high(v.m.a,0);
            v.tail ==> (k < 0 || m > u128::MAX || (k > 38 && m > 0))
        }

        pub(super) open spec fn fits(m: int, z: Result<u128, ConversionError>) -> bool {
            if m > u128::MAX { z == Err(ConversionError::Range) }
            else { z == Ok(m as u128) }
        }

        pub(super) open spec fn scale_result(v: Value, s: i32, mode: Option<Rounding>,
                                              z: Result<u128, ConversionError>) -> bool {
            let k = v.e as int + s as int;
            let m = high(v.m.a,0);
            let v = scale_view(v,s);
            if v.zero { z == Ok(0u128) }
            else if k > 0 { fits(m * pow(10,k as nat), z) }
            else {
                match v.quotient {
                    None => z == Err(ConversionError::Range),
                    Some(q) => {
                        if !v.lost { z == Ok(q) }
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
