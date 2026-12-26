//! Run the General Decimal Arithmetic operations of the ten IEEE words
//! against the arbitrary-precision context with the same limits. The model
//! and specification tests check that context independently.
#![cfg(test)]

use std::ops::Neg;

use numkit::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Context, ConversionError, Decimal, DecimalDivRem,
    DecimalInterchange, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, InterchangeContext, Rounding, Status,
};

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

/// Values at each boundary of a format, plus ordinary and special operands.
fn literals(p: usize, emax: i64) -> Vec<String> {
    let nines = "9".repeat(p);
    let (top, tiny) = (emax - p as i64 + 1, 2 - emax - p as i64);
    let mut all = vec![
        "0".into(),
        "0.00".into(),
        format!("0E{top}"),
        format!("0E{tiny}"),
        "1".into(),
        "1.0".into(),
        "1E+1".into(),
        "2".into(),
        "3".into(),
        "7".into(),
        "0.5".into(),
        "2.5".into(),
        "10110".into(),
        "1100".into(),
        "12.30".into(),
        p.to_string(),
        (p + 1).to_string(),
        (2 * (emax + p as i64)).to_string(),
        (2 * (emax + p as i64) + 1).to_string(),
        "1".repeat(p),
        "5".repeat(p),
        nines.clone(),
        format!("{nines}E-1"),
        format!("{nines}E{top}"),
        format!("1E{emax}"),
        format!("100E{}", top - 2),
        format!("1E{}", 1 - emax),
        format!("{nines}E{tiny}"),
        format!("1E{tiny}"),
        format!("10E{tiny}"),
        "Infinity".into(),
        "NaN".into(),
        "NaN12".into(),
        "sNaN34".into(),
    ];
    let negative = all.iter().map(|s| format!("-{s}")).collect::<Vec<_>>();
    all.extend(negative);
    all
}

/// Compare the value, exponent, sign and diagnostic, then every condition.
#[track_caller]
fn check<T: DecimalInterchange + Into<Decimal>>(
    name: &str,
    args: &[&str],
    native: impl FnOnce(&mut InterchangeContext) -> T,
    general: impl FnOnce(&mut Context) -> Decimal,
    mut cx: InterchangeContext,
    mut c: Context,
) {
    let x = native(&mut cx);
    let y = general(&mut c);
    // Numbers that the general context leaves outside the format, such as an
    // unchanged operand, cannot occur here because every operand fits it.
    let z: Decimal = x.into();
    assert!(
        z.total_cmp(&y).is_eq() && x.is_canonical(),
        "{name} {args:?} {:?}: {z} {y}",
        c.rounding
    );
    assert_eq!(cx.status(), c.status(), "{name} {args:?} {:?}", c.rounding);
}

fn compare<T>(general: Context)
where
    T: DecimalInterchange + DecimalDivRem + Into<Decimal> + Neg<Output = T>,
{
    let text = literals(T::DIGITS, T::EMAX);
    let all = text
        .iter()
        .map(|s| {
            // Folding down can change the exponent of an extreme literal.
            let x = T::parse_round(s, Rounding::HalfEven).unwrap().0;
            let d: Decimal = x.into();
            (s.as_str(), x, d)
        })
        .collect::<Vec<_>>();
    for (k, mode) in MODES.into_iter().enumerate() {
        let cx = InterchangeContext::new(mode);
        let c = general.with_rounding(mode);
        for (i, (s, x, a)) in all.iter().enumerate() {
            let (x, args) = (*x, [*s]);
            macro_rules! unary {
                ($($name:ident)*) => {$(
                    check(stringify!($name), &args, |c| c.$name(x), |c| c.$name(a), cx, c);
                )*};
            }
            unary!(abs plus minus reduce logb invert next_plus next_minus round_to_int integral_value);
            assert_eq!(x.class(), c.class(a), "{s}");
            assert_eq!(x.is_normal(), c.is_normal(a), "{s}");
            assert_eq!(x.is_subnormal(), c.is_subnormal(a), "{s}");
            for (j, (t, y, b)) in all.iter().enumerate() {
                // Every pair rounds half-even and in one or two of the other modes.
                if mode != Rounding::HalfEven && (i + j + k) % 4 != 0 {
                    continue;
                }
                let (y, args) = (*y, [*s, *t]);
                macro_rules! binary {
                    ($($name:ident $other:ident)*) => {$(
                        check(stringify!($name), &args, |c| c.$name(x, y), |c| c.$other(a, b), cx, c);
                    )*};
                }
                binary!(add add sub sub mul mul div div rem rem div_int div_int
                    rem_near rem_near quantize_like quantize_like scaleb_like scaleb
                    next_toward next_toward max max min min max_mag max_mag min_mag min_mag);
                if mode == Rounding::HalfEven {
                    // These never round.
                    binary!(compare compare compare_signal compare_signal shift shift
                        rotate rotate and and or or xor xor);
                }
            }
        }
    }
    // Conversions share the syntax and the treatment of long exponents.
    let long = "9".repeat(60);
    for s in [
        "1.234567890123456789012345678901234567890123456789012345678901234567890123",
        "-0E+99999999999999999999",
        &format!("1E+{long}"),
        &format!("-1E-{long}"),
        &format!("0E-{long}"),
        "+017.50",
        "-inf",
        "nAn9",
        "1e",
        "",
        " 1",
        &format!("NaN{}", "9".repeat(T::DIGITS)),
    ] {
        for mode in MODES {
            let cx = InterchangeContext::new(mode);
            let c = general.with_rounding(mode);
            check("parse", &[s], |c| c.parse::<T>(s), |c| c.parse(s), cx, c);
        }
    }
    let cx = InterchangeContext::default();
    let ten: Decimal = cx.radix::<T>().into();
    assert!(ten.total_cmp(&general.radix()).is_eq());
}

macro_rules! formats {
    ($($name:ident $t:ident $context:ident;)*) => {$(
        #[test]
        fn $name() {
            compare::<$t>(Context::$context);
        }
    )*};
}
formats! {
    bid32 Bid32 DECIMAL32;
    bid64 Bid64 DECIMAL64;
    bid96 Bid96 DECIMAL96;
    bid128 Bid128 DECIMAL128;
    bid256 Bid256 DECIMAL256;
    dpd32 Dpd32 DECIMAL32;
    dpd64 Dpd64 DECIMAL64;
    dpd96 Dpd96 DECIMAL96;
    dpd128 Dpd128 DECIMAL128;
    dpd256 Dpd256 DECIMAL256;
}

/// The exact parsers reject an exponent outside every format as malformed.
/// Rounding conversions accept the syntax and overflow.
#[test]
fn long_exponents() {
    let s = "1E+9223372036854775808";
    assert_eq!(Bid64::parse_exact(s), Err(ConversionError::Invalid));
    assert_eq!(Bid64::parse_quantum(s), Err(ConversionError::Invalid));
    let (x, flags) = Bid64::parse_round(s, Rounding::Down).unwrap();
    assert_eq!(x, Bid64::MAX);
    assert!(flags.contains(Status::OVERFLOW));
    assert_eq!(s.parse::<Bid64>().unwrap(), Bid64::INFINITY);
}

/// Traps are checked on request, with the condition and its aggregate signal.
#[test]
fn signals() {
    let mut cx = InterchangeContext::default();
    cx.traps = Status::INVALID_OPERATION;
    assert!(cx.parse::<Bid64>("ten").is_nan());
    assert_eq!(cx.check(), Err(Status::INVALID_OPERATION));
    assert_eq!(
        cx.clear_status(),
        Status::CONVERSION_SYNTAX | Status::INVALID_OPERATION
    );
    assert!(cx.div_int(Bid64::MAX, Bid64::ONE).is_nan());
    assert_eq!(
        cx.status(),
        Status::DIVISION_IMPOSSIBLE | Status::INVALID_OPERATION
    );
}
