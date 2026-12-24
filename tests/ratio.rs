//! Exact 128-bit fractions against 1024-bit integers.
use core::cmp::Ordering;

use decimal::{
    Bid32, Bid64, Bid128, Bid256, Compact64, ConversionError, DecimalConvert, DotNetDecimal, Dpd64,
    Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Ratio128, Rounding, Scaled128,
    Scaled256, d64,
};
use ruint::Uint;

type Result = core::result::Result<(), Box<dyn std::error::Error>>;
type U = Uint<1024, 16>;

const MODES: [Rounding; 8] = [
    Rounding::HalfEven,
    Rounding::HalfUp,
    Rounding::HalfDown,
    Rounding::Down,
    Rounding::Up,
    Rounding::Ceiling,
    Rounding::Floor,
    Rounding::ZeroFiveUp,
];

fn r(n: i128, d: u128) -> Ratio128 {
    Ratio128::new(n, d).expect("nonzero denominator")
}

fn wide(n: u128) -> U {
    U::from(n)
}

/// Reduce by Euclid's algorithm and narrow, without the library.
fn reduce(neg: bool, n: U, d: U) -> core::result::Result<(i128, u128), ConversionError> {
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

fn check(a: Ratio128, b: Ratio128) {
    let parts = |x: core::result::Result<Ratio128, ConversionError>| {
        x.map(|x| (x.numerator(), x.denominator()))
    };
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

    fn ratio(&mut self) -> Ratio128 {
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

/// An intermediate overflow must not reject a result that fits.
#[test]
fn overflow_is_exact() -> Result {
    let a = r(i128::MAX, 1 << 100);
    let b = r(-(i128::MAX - (1 << 101)), 1 << 100);
    assert_eq!(a.checked_add(b)?, Ratio128::from_i128(2));
    let tiny = r(1, u128::MAX);
    assert_eq!(tiny.checked_sub(tiny)?, Ratio128::ZERO);
    assert_eq!(tiny.checked_mul(tiny), Err(ConversionError::Range));
    assert_eq!(tiny.checked_recip(), Err(ConversionError::Range));
    let min = Ratio128::from_i128(i128::MIN);
    assert_eq!(min.checked_neg(), Err(ConversionError::Range));
    assert_eq!(min.checked_recip()?, r(-1, 1 << 127));
    assert_eq!(min.checked_recip()?.checked_recip()?, min);
    assert_eq!(
        Ratio128::ZERO.checked_recip(),
        Err(ConversionError::DivisionByZero)
    );
    assert_eq!(Ratio128::new(1, 0), Err(ConversionError::DivisionByZero));
    Ok(())
}

#[test]
fn const_and_text() -> Result {
    const THIRD: core::result::Result<Ratio128, ConversionError> = Ratio128::new(-2, 6);
    const RATE: core::result::Result<Ratio128, ConversionError> =
        Ratio128::const_from_exact(Fixed64::<4>::from_raw(425).const_operand());
    const CENTS: core::result::Result<Fixed64<2>, ConversionError> = match THIRD {
        Ok(x) => Fixed64::from_ratio_round(x, Rounding::Floor),
        Err(e) => Err(e),
    };
    assert_eq!(THIRD?.to_string(), "-1/3");
    assert_eq!(RATE?.to_string(), "17/400");
    assert_eq!(CENTS?.raw(), -34);
    assert_eq!(Ratio128::from(7).to_string(), "7");
    assert_eq!(Ratio128::default(), Ratio128::ZERO);
    Ok(())
}

#[test]
fn from_decimals() -> Result {
    let same = |x: Ratio128, n, d| assert_eq!((x.numerator(), x.denominator()), (n, d));
    same(Ratio128::try_from_exact(&"-1.250".parse::<d64>()?)?, -5, 4);
    same(Ratio128::try_from_exact(&"-0.00".parse::<Dpd64>()?)?, 0, 1);
    same(
        Ratio128::try_from_exact(&"3E+5".parse::<Bid256>()?)?,
        300_000,
        1,
    );
    same(
        Ratio128::try_from_exact(&Fixed128::<38>::MIN)?,
        i128::MIN >> 38,
        5u128.pow(38),
    );
    same(Ratio128::from(u64::MAX), u64::MAX.into(), 1);
    // Cancellation can bring a longer coefficient or scale into range.
    let long = Fixed256::<60>::try_from_exact(&"0.125".parse::<d64>()?)?;
    same(Ratio128::try_from_exact(&long)?, 1, 8);
    same(Ratio128::const_from_exact(long.const_operand())?, 1, 8);
    for x in [d64::NAN, d64::INFINITY] {
        assert_eq!(
            Ratio128::try_from_exact(&x),
            Err(ConversionError::NonFinite)
        );
        let x = Ratio128::const_from_exact(x.const_operand());
        assert_eq!(x, Err(ConversionError::NonFinite));
    }
    for x in ["1E+39", "1E-39", "1E-300", "1E+300"] {
        let x = x.parse::<d64>()?;
        assert_eq!(Ratio128::try_from_exact(&x), Err(ConversionError::Range));
    }
    #[cfg(feature = "alloc")]
    {
        let x = format!("0.5{}", "0".repeat(90)).parse::<decimal::Decimal>()?;
        same(Ratio128::try_from_exact(&x)?, 1, 2);
        let x = "9".repeat(60).parse::<decimal::Decimal>()?;
        assert_eq!(Ratio128::try_from_exact(&x), Err(ConversionError::Range));
    }
    Ok(())
}

/// Every coefficient of two digits at every scale through 38, compared to
/// the wide path, which the padded coefficient takes.
#[test]
fn scales_cancel() -> Result {
    let mut rng = Random(0x9e37_79b9_7f4a_7c15_f39c_c060_5ced_c834);
    for scale in 0..=38 {
        for i in 0..200 {
            let n = if i < 100 {
                i
            } else {
                let k = (rng.next() >> 64) as u32 % 39;
                (rng.short() >> 90) * 10u128.pow(k).isqrt()
            };
            let x = Scaled128::new(n as i128, scale);
            let expected = reduce(false, wide(n), wide(10u128.pow(scale as u32)))?;
            let got = Ratio128::try_from_exact(&x)?;
            assert_eq!((got.numerator(), got.denominator()), expected, "{x}");
            let (p, q) = x.to_ratio()?;
            assert_eq!(p, Fixed256::from_i128(expected.0));
            assert_eq!(q, Fixed256::from_i128(expected.1 as i128));
        }
    }
    Ok(())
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
        Rounding::Down => false,
        Rounding::Up => true,
        Rounding::Ceiling => !neg,
        Rounding::Floor => neg,
        Rounding::ZeroFiveUp => last.is_multiple_of(5),
    };
    q + U::from(up as u8)
}

/// Fractions that end on a midpoint, terminate late or never terminate.
fn samples() -> Vec<Ratio128> {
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
                    let got = <$t>::from_ratio_round(x, mode);
                    if m > limit {
                        assert_eq!(got, Err(ConversionError::Range), "{x} {mode:?}");
                    } else {
                        let words = got.expect("in range").const_operand();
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

#[test]
fn other_destinations() -> Result {
    let third = r(-1, 3);
    let half = r(5, 2);
    let mode = Rounding::HalfEven;
    let text = Numeric::<5, 4>::from_ratio_round(third, mode)?.to_string();
    assert_eq!(text, "-0.3333");
    assert_eq!(
        Numeric::<3, 2>::from_ratio_round(r(1000, 1), mode),
        Err(ConversionError::Range)
    );
    // Runtime scales keep the shortest exact form.
    assert_eq!(Compact64::from_ratio_round(half, mode)?.to_string(), "2.5");
    assert_eq!(Scaled256::from_ratio_round(half, mode)?.to_string(), "2.5");
    let x = DotNetDecimal::from_ratio_round(third, mode)?;
    assert_eq!(x.to_string(), format!("-0.{}", "3".repeat(28)));
    assert_eq!(
        Bid32::from_ratio_round(third, mode)?.to_string(),
        "-0.3333333"
    );
    assert_eq!(
        Bid128::from_ratio_round(r(360, 1), mode)?.to_string(),
        "360"
    );
    assert!(Bid64::from_ratio_round(Ratio128::ZERO, mode)?.is_zero());
    Ok(())
}

/// Values, signs and exponents of every IEEE destination.
#[cfg(feature = "alloc")]
#[test]
fn matches_context_division() -> Result {
    use decimal::{Bid96, Context, Decimal, Dpd256};
    macro_rules! ieee {
        ($($t:ty, $p:literal;)*) => {$(
            for x in samples() {
                for mode in MODES {
                    let mut cx = Context::new($p)?.with_rounding(mode);
                    let z = cx.from_ratio(x.numerator().into(), x.denominator().into());
                    let got = Decimal::from(<$t>::from_ratio_round(x, mode)?);
                    assert_eq!(got.to_string(), z.to_string(), "{x} {mode:?}");
                }
            }
        )*};
    }
    ieee! { Bid32, 7; Bid64, 16; Bid96, 25; Bid128, 34; Bid256, 70; Dpd64, 16; Dpd256, 70; }
    Ok(())
}

#[test]
fn denominators_can_be_limited() -> Result {
    let pi = Ratio128::try_from_exact(&"3.141592653589793".parse::<d64>()?)?;
    assert_eq!(pi.limit_denominator(100)?, r(311, 99));
    assert_eq!(pi.limit_denominator(1)?, r(3, 1));
    assert_eq!(pi.limit_denominator(0), Err(ConversionError::Invalid));
    assert_eq!(r(-1, 3).limit_denominator(3)?, r(-1, 3));
    assert_eq!(r(1, u128::MAX).limit_denominator(u64::MAX)?, Ratio128::ZERO);
    let x = r(i128::MIN, u128::MAX);
    assert_eq!(x.limit_denominator(9)?, r(-1, 2));
    assert_eq!(r(i128::MIN, 3).limit_denominator(1)?.denominator(), 1);
    Ok(())
}
