//! Native sums, comparisons and decimal rounding against 1024-bit integers.
#![cfg(test)]
use core::cmp::Ordering;

use numkit::{
    ConversionError, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Rational32, Rational64,
    Rational128, Rounding, Status,
};
use ruint::Uint;

type U = Uint<1024, 16>;

const MODES: [Rounding; 10] = [
    Rounding::HalfEven,
    Rounding::HalfUp,
    Rounding::HalfDown,
    Rounding::HalfCeiling,
    Rounding::HalfFloor,
    Rounding::Down,
    Rounding::Up,
    Rounding::Ceiling,
    Rounding::Floor,
    Rounding::ZeroFiveUp,
];

fn r(n: i128, d: u128) -> Rational128 {
    Rational128::new(n, d).expect("nonzero denominator")
}

fn wide(n: u128) -> U {
    U::from(n)
}

/// Reduce by Euclid's algorithm and narrow, without the library.
fn reduce(neg: bool, n: U, d: U) -> Result<(i128, u128), ConversionError> {
    let (mut a, mut b) = (n, d);
    while b != U::ZERO {
        (a, b) = (b, a % b);
    }
    let range = |_| ConversionError::Range;
    let n = u128::try_from(n / a).map_err(range)?;
    let d = u128::try_from(d / a).map_err(range)?;
    let n = if neg {
        0i128.checked_sub_unsigned(n)
    } else {
        i128::try_from(n).ok()
    };
    Ok((n.ok_or(ConversionError::Range)?, d))
}

/// Signed sum of magnitudes.
fn add(a: (bool, U), b: (bool, U)) -> (bool, U) {
    if a.0 == b.0 {
        (a.0, a.1 + b.1)
    } else if a.1 >= b.1 {
        (a.0, a.1 - b.1)
    } else {
        (b.0, b.1 - a.1)
    }
}

fn check(a: Rational128, b: Rational128) {
    let parts =
        |x: Result<Rational128, ConversionError>| x.map(|x| (x.numerator(), x.denominator()));
    let (x, y) = (a.numerator(), b.numerator());
    let (n, m) = (wide(x.unsigned_abs()), wide(y.unsigned_abs()));
    let (d, e) = (wide(a.denominator()), wide(b.denominator()));
    let (s, t) = (x < 0, y < 0);
    let (neg, sum) = add((s, n * e), (t, m * d));
    assert_eq!(
        parts(a.checked_add(b)),
        reduce(neg, sum, d * e),
        "{a} + {b}"
    );
    let (neg, sum) = add((s, n * e), (!t, m * d));
    assert_eq!(
        parts(a.checked_sub(b)),
        reduce(neg, sum, d * e),
        "{a} - {b}"
    );
    let order = if sum == U::ZERO {
        Ordering::Equal
    } else if neg {
        Ordering::Less
    } else {
        Ordering::Greater
    };
    assert_eq!(a.cmp(&b), order, "{a} <=> {b}");
    assert_eq!(a == b, order.is_eq());
    let product = reduce(s != t, n * m, d * e);
    assert_eq!(parts(a.checked_mul(b)), product, "{a} * {b}");
    let quotient = if y == 0 {
        Err(ConversionError::DivisionByZero)
    } else {
        reduce(s != t, n * e, d * m)
    };
    assert_eq!(parts(a.checked_div(b)), quotient, "{a} / {b}");
}

/// Deterministic words, shortened by a random shift.
struct Random(u128);

impl Random {
    fn next(&mut self) -> u128 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn short(&mut self) -> u128 {
        let shift = (self.next() >> 64) % 128;
        self.next() >> shift
    }

    fn ratio(&mut self) -> Rational128 {
        let n = self.short() as i128;
        r(
            if self.next() & 4 == 0 {
                n
            } else {
                n.wrapping_neg()
            },
            self.short().max(1),
        )
    }
}

#[test]
fn small_fractions() {
    let mut all = Vec::new();
    for n in -12..=12 {
        for d in 1..=12 {
            all.push(r(n, d));
        }
    }
    for &a in &all {
        for &b in &all {
            check(a, b);
        }
    }
}

#[test]
fn limits() {
    let big = [
        i128::MIN,
        i128::MIN + 1,
        -(1 << 63),
        -1,
        0,
        1,
        (1 << 63) - 1,
        1 << 63,
        1 << 64,
        i128::MAX - 1,
        i128::MAX,
    ];
    let mut all = Vec::new();
    for n in big {
        for d in big {
            if d != 0 {
                all.push(r(n, d.unsigned_abs()));
            }
        }
        all.push(r(n, u128::MAX));
        all.push(r(n, u128::MAX - 1));
        all.push(r(n, 10u128.pow(38)));
    }
    for &a in &all {
        for &b in &all {
            check(a, b);
        }
    }
}

#[test]
fn random_fractions() {
    let mut rng = Random(0x0123_4567_89ab_cdef_0f1e_2d3c_4b5a_6978);
    for _ in 0..40_000 {
        let (a, b) = (rng.ratio(), rng.ratio());
        check(a, b);
        // A shared factor in the denominators, and full cancellation.
        let g = rng.short() >> 64 | 1;
        let (x, y) = (rng.short() >> 66 | 1, rng.short() >> 66 | 1);
        check(r(a.numerator(), g * x), r(b.numerator(), g * y));
        if let Ok(c) = a.checked_add(b) {
            assert_eq!(c.checked_sub(b), Ok(a));
        }
    }
}

/// Round a magnitude to an integer by definition.
fn round(n: U, d: U, neg: bool, mode: Rounding) -> U {
    let (q, rem) = n.div_rem(d);
    if rem == U::ZERO {
        return q;
    }
    let half = (rem + rem).cmp(&d);
    let last = (q % U::from(10)).to::<u8>();
    let up = match mode {
        Rounding::HalfEven => half.is_gt() || half.is_eq() && last % 2 == 1,
        Rounding::HalfUp => half.is_ge(),
        Rounding::HalfDown => half.is_gt(),
        Rounding::HalfCeiling => half.is_gt() || half.is_eq() && !neg,
        Rounding::HalfFloor => half.is_gt() || half.is_eq() && neg,
        Rounding::Down => false,
        Rounding::Up => true,
        Rounding::Ceiling => !neg,
        Rounding::Floor => neg,
        Rounding::ZeroFiveUp => last.is_multiple_of(5),
    };
    q + U::from(up as u8)
}

/// Fractions that end on a midpoint, terminate late or never terminate.
fn samples() -> Vec<Rational128> {
    let mut all = Vec::new();
    for n in [0, 1, 5, 15, 25, 1005, 99_995, i128::MAX, i128::MIN] {
        for d in [
            1,
            2,
            3,
            7,
            8,
            1000,
            1 << 20,
            1 << 127,
            10u128.pow(38),
            u128::MAX,
        ] {
            all.extend([r(n, d), r(n.wrapping_neg(), d)]);
        }
    }
    let mut rng = Random(0x1f83_d9ab_fb41_bd6b_5be0_cd19_137e_2179);
    all.extend((0..3_000).map(|_| rng.ratio()));
    all
}

#[test]
fn rounds_once_to_fixed() {
    macro_rules! fixed {
        ($($t:ty, $scale:literal, $bits:literal;)*) => {$(
            for x in samples() {
                let neg = x.numerator() < 0;
                let mut n = wide(x.numerator().unsigned_abs());
                let mut d = wide(x.denominator());
                let power = U::from(10).pow(U::from(i32::unsigned_abs($scale)));
                if $scale >= 0 { n *= power } else { d *= power }
                for mode in MODES {
                    let m = round(n, d, neg, mode);
                    let limit = (U::from(1) << ($bits - 1)) - U::from(!neg as u8);
                    let got = <$t>::from_rational_round(x.widen(), mode);
                    if m > limit {
                        assert_eq!(got, Err(ConversionError::Range), "{x} {mode:?}");
                    } else {
                        let (got, flags) = got.expect("in range");
                        assert_eq!(flags.contains(Status::INEXACT), n % d != U::ZERO, "{x}");
                        let words = got.const_operand();
                        let exact = Fixed256::<{ $scale }>::const_from_exact(words).expect("fits");
                        let words = m.as_limbs();
                        let mut m = Fixed256::from_raw([words[0], words[1], words[2], words[3]]);
                        if neg && m != Fixed256::MIN {
                            m = Fixed256::ZERO.checked_sub(m).expect("in range");
                        }
                        assert_eq!(exact, m, "{x} {mode:?}");
                    }
                }
            }
        )*};
    }
    fixed! {
        Fixed32<4>, 4, 32;
        Fixed64<2>, 2, 64;
        Fixed64<18>, 18, 64;
        Fixed64<-3>, -3, 64;
        Fixed96<20>, 20, 96;
        Fixed128<0>, 0, 128;
        Fixed128<38>, 38, 128;
        Fixed128<60>, 60, 128;
        Fixed256<18>, 18, 256;
        Fixed256<76>, 76, 256;
        Fixed256<100>, 100, 256;
    }
}

/// Signed words of each width, including the largest denominators.
#[test]
fn narrow_order() -> Result<(), ConversionError> {
    let n = [
        i32::MIN,
        i32::MIN + 1,
        -2,
        -1,
        0,
        1,
        2,
        i32::MAX - 1,
        i32::MAX,
    ];
    let d = [1, 2, 3, u32::MAX - 1, u32::MAX];
    let all: Vec<_> = n.iter().flat_map(|&n| d.map(|d| (n, d))).collect();
    let long =
        |(n, d): (i32, u32)| Rational64::new(i64::from(n) << 32, u64::from(d) << 32 | u64::from(d));
    for &(a, b) in &all {
        for &(c, e) in &all {
            let order = (i128::from(a) * i128::from(e)).cmp(&(i128::from(c) * i128::from(b)));
            assert_eq!(Rational32::new(a, b)?.cmp(&Rational32::new(c, e)?), order);
            assert_eq!(long((a, b))?.cmp(&long((c, e))?), order);
        }
    }
    let min = Rational64::new(i64::MIN, u64::MAX)?;
    assert!(min < Rational64::new(i64::MIN + 1, u64::MAX)?);
    assert!(Rational64::from_integer(i64::MIN) < min);
    Ok(())
}

/// Compact and 256-bit quotients in every IEEE precision, with the exponent
/// and the flags that division in a context gives.
#[cfg(feature = "alloc")]
#[test]
fn rounds_once_to_ieee() -> Result<(), Box<dyn std::error::Error>> {
    use numkit::{
        Bid32, Bid64, Bid96, Bid128, Bid256, BigInt, BigUint, Context, Decimal, Rational256,
    };
    type Word = Uint<256, 4>;
    let mut rng = Random(0x6a09_e667_f3bc_c908_bb67_ae85_84ca_a73b);
    let mut all: Vec<_> = samples()
        .into_iter()
        .step_by(3)
        .map(Rational128::widen)
        .collect();
    let mut limbs = |shift: usize| -> Word {
        let (a, b) = (rng.next(), rng.next());
        let x = Word::from(a) << 128 | Word::from(b);
        x >> shift
    };
    for i in 0..1_000 {
        let n = Fixed256::from_raw(limbs(i % 251).into_limbs());
        let d = limbs(i * 7 % 251) | Word::from(1);
        all.push(Rational256::new(n, d.into_limbs())?);
    }
    // Exact quotients of long operands, and ties beyond 128 bits.
    let five = Word::from(5).pow(Word::from(100));
    for d in [Word::from(1) << 255, Word::from(1) << 200, five] {
        for n in [1, 3, 1 << 100, i128::MAX, i128::MIN] {
            all.push(Rational256::new(Fixed256::from_i128(n), d.into_limbs())?);
        }
    }
    macro_rules! ieee {
        ($($t:ty, $p:literal;)*) => {$(
            for &x in &all {
                let bytes: Vec<_> = x.denominator().iter().flat_map(|w| w.to_le_bytes()).collect();
                let d = BigUint::from_bytes_le(&bytes);
                let n: BigInt = x.numerator().to_string().parse().expect("an integer");
                for mode in MODES {
                    let mut cx = Context::new($p)?.with_rounding(mode);
                    let z = cx.from_ratio(n.clone(), d.clone());
                    let (got, flags) = <$t>::from_rational_round(x, mode)?;
                    assert_eq!(Decimal::from(got).to_string(), z.to_string(), "{x} {mode:?}");
                    assert_eq!(flags, cx.status(), "{x} {mode:?}");
                }
            }
        )*};
    }
    ieee! { Bid32, 7; Bid64, 16; Bid96, 25; Bid128, 34; Bid256, 70; }
    Ok(())
}
