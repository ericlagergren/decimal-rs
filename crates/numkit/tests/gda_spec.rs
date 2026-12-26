//! The General Decimal Arithmetic specification, version 1.70 of 25 March
//! 2009. The first half runs every worked example in the document. The second
//! half checks rules that the examples leave open, by section title.
//!
//! These tests need no external files. The published test vectors run
//! separately, in `dectest.rs`.
#![cfg(test)]

use numkit::{Context, Decimal, Rounding, Status};

const MODES: [Rounding; 10] = [
    Rounding::Down,
    Rounding::HalfUp,
    Rounding::HalfEven,
    Rounding::Ceiling,
    Rounding::Floor,
    Rounding::HalfDown,
    Rounding::HalfCeiling,
    Rounding::HalfFloor,
    Rounding::Up,
    Rounding::ZeroFiveUp,
];

fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

/// The context assumed by the examples: nine digits, ties away from zero, no
/// traps, and the exponent bounds given for next-plus, class and is-normal.
fn context() -> Context {
    Context::new(9)
        .unwrap()
        .with_exponents(-999, 999)
        .unwrap()
        .with_rounding(Rounding::HalfUp)
}

/// Every operation in the specification by its own name. A name that is
/// missing here is an operation the crate does not provide.
fn evaluate(c: &mut Context, op: &str, args: &[&str]) -> String {
    let v = args.iter().map(|s| d(s)).collect::<Vec<_>>();
    let bit = |b: bool| Decimal::from(u8::from(b));
    let z = match (op, v.as_slice()) {
        ("abs", [x]) => c.abs(x),
        ("add", [x, y]) => c.add(x, y),
        ("and", [x, y]) => c.and(x, y),
        ("canonical" | "copy", [x]) => x.clone(),
        ("class", [x]) => return c.class(x).into(),
        ("compare", [x, y]) => c.compare(x, y),
        ("compare-signal", [x, y]) => c.compare_signal(x, y),
        ("compare-total", [x, y]) => Decimal::from(x.total_cmp(y) as i8),
        ("compare-total-magnitude", [x, y]) => Decimal::from(x.total_cmp_abs(y) as i8),
        ("copy-abs", [x]) => x.abs(),
        ("copy-negate", [x]) => -x,
        ("copy-sign", [x, y]) => x.copy_sign(y),
        ("divide", [x, y]) => c.div(x, y),
        ("divide-integer", [x, y]) => c.div_int(x, y),
        ("exp", [x]) => c.exp(x),
        ("fused-multiply-add", [x, y, z]) => c.fma(x, y, z),
        ("invert", [x]) => c.invert(x),
        // A Decimal has a single encoding of each abstract value.
        ("is-canonical", [_]) => Decimal::ONE,
        ("is-finite", [x]) => bit(x.is_finite()),
        ("is-infinite", [x]) => bit(x.is_infinite()),
        ("is-NaN", [x]) => bit(x.is_nan()),
        ("is-normal", [x]) => bit(c.is_normal(x)),
        ("is-qNaN", [x]) => bit(x.is_nan() && !x.is_signaling()),
        ("is-signed", [x]) => bit(x.is_sign_negative()),
        ("is-sNaN", [x]) => bit(x.is_signaling()),
        ("is-subnormal", [x]) => bit(c.is_subnormal(x)),
        ("is-zero", [x]) => bit(x.is_zero()),
        ("ln", [x]) => c.ln(x),
        ("log10", [x]) => c.log10(x),
        ("logb", [x]) => c.logb(x),
        ("max", [x, y]) => c.max(x, y),
        ("max-magnitude", [x, y]) => c.max_mag(x, y),
        ("min", [x, y]) => c.min(x, y),
        ("min-magnitude", [x, y]) => c.min_mag(x, y),
        ("minus", [x]) => c.minus(x),
        ("multiply", [x, y]) => c.mul(x, y),
        ("next-minus", [x]) => c.next_minus(x),
        ("next-plus", [x]) => c.next_plus(x),
        ("next-toward", [x, y]) => c.next_toward(x, y),
        ("or", [x, y]) => c.or(x, y),
        ("plus", [x]) => c.plus(x),
        ("power", [x, y]) => c.pow(x, y),
        ("quantize", [x, y]) => c.quantize_like(x, y),
        ("radix", []) => c.radix(),
        ("reduce", [x]) => c.reduce(x),
        ("remainder", [x, y]) => c.rem(x, y),
        ("remainder-near", [x, y]) => c.rem_near(x, y),
        ("rotate", [x, y]) => c.rotate(x, y),
        ("round-to-integral-exact", [x]) => c.round_to_int(x),
        ("round-to-integral-value", [x]) => c.integral_value(x),
        ("samequantum", [x, y]) => bit(x.same_quantum(y)),
        ("scaleb", [x, y]) => c.scaleb(x, y),
        ("shift", [x, y]) => c.shift(x, y),
        ("square-root", [x]) => c.sqrt(x),
        ("subtract", [x, y]) => c.sub(x, y),
        ("xor", [x, y]) => c.xor(x, y),
        _ => panic!("unknown operation {op} {args:?}"),
    };
    z.to_string()
}

/// One and two operand operations that follow the general rules for NaNs.
const UNARY: [&str; 13] = [
    "abs",
    "exp",
    "ln",
    "log10",
    "logb",
    "minus",
    "next-minus",
    "next-plus",
    "plus",
    "reduce",
    "round-to-integral-exact",
    "round-to-integral-value",
    "square-root",
];
const BINARY: [&str; 15] = [
    "add",
    "compare",
    "compare-signal",
    "divide",
    "divide-integer",
    "multiply",
    "next-toward",
    "power",
    "quantize",
    "remainder",
    "remainder-near",
    "rotate",
    "scaleb",
    "shift",
    "subtract",
];

/// Quiet operations that ignore the context and never raise a condition.
const QUIET: [&str; 19] = [
    "canonical",
    "class",
    "compare-total",
    "compare-total-magnitude",
    "copy",
    "copy-abs",
    "copy-negate",
    "copy-sign",
    "is-canonical",
    "is-finite",
    "is-infinite",
    "is-NaN",
    "is-normal",
    "is-qNaN",
    "is-signed",
    "is-sNaN",
    "is-subnormal",
    "is-zero",
    "samequantum",
];

/// Run one operation in a fresh context and return its text and conditions.
fn case(c: Context, line: &str) -> (String, Status) {
    let mut c = c;
    c.clear_status();
    let v = line.split_whitespace().collect::<Vec<_>>();
    let z = evaluate(&mut c, v[0], &v[1..]);
    (z, c.status())
}

/// Each line is an operation, its operands and the documented result.
const EXAMPLES: &str = "
add 12 7.00 -> 19.00
add Infinity 1 -> Infinity
add NaN 1 -> NaN
add NaN Infinity -> NaN
subtract 1 Infinity -> -Infinity
multiply -1 Infinity -> -Infinity
subtract -0 0 -> -0
multiply -1 0 -> -0
divide 1 0 -> Infinity
divide 1 -0 -> -Infinity
divide -1 0 -> -Infinity
abs 2.1 -> 2.1
abs -100 -> 100
abs 101.5 -> 101.5
abs -101.5 -> 101.5
add 1E+2 1E+4 -> 1.01E+4
subtract 1.3 1.07 -> 0.23
subtract 1.3 1.30 -> 0.00
subtract 1.3 2.07 -> -0.77
compare 2.1 3 -> -1
compare 2.1 2.1 -> 0
compare 2.1 2.10 -> 0
compare 3 2.1 -> 1
compare 2.1 -3 -> 1
compare -3 2.1 -> -1
divide 1 3 -> 0.333333333
divide 2 3 -> 0.666666667
divide 5 2 -> 2.5
divide 1 10 -> 0.1
divide 12 12 -> 1
divide 8.00 2 -> 4.00
divide 2.400 2.0 -> 1.20
divide 1000 100 -> 10
divide 1000 1 -> 1000
divide 2.40E+6 2 -> 1.20E+6
divide-integer 2 3 -> 0
divide-integer 10 3 -> 3
divide-integer 1 0.3 -> 3
exp -Infinity -> 0
exp -1 -> 0.367879441
exp 0 -> 1
exp 1 -> 2.71828183
exp 0.693147181 -> 2.00000000
exp +Infinity -> Infinity
fused-multiply-add 3 5 7 -> 22
fused-multiply-add 3 -5 7 -> -8
fused-multiply-add 888565290 1557.96930 -86087.7578 -> 1.38435736E+12
ln 0 -> -Infinity
ln 1.000 -> 0
ln 2.71828183 -> 1.00000000
ln 10 -> 2.30258509
ln +Infinity -> Infinity
log10 0 -> -Infinity
log10 0.001 -> -3
log10 1.000 -> 0
log10 2 -> 0.301029996
log10 10 -> 1
log10 70 -> 1.84509804
log10 +Infinity -> Infinity
max 3 2 -> 3
max -10 3 -> 3
max 1.0 1 -> 1
max 7 NaN -> 7
min 3 2 -> 2
min -10 3 -> -10
min 1.0 1 -> 1.0
min 7 NaN -> 7
plus 1.3 -> 1.3
plus -1.3 -> -1.3
minus 1.3 -> -1.3
minus -1.3 -> 1.3
multiply 1.20 3 -> 3.60
multiply 7 3 -> 21
multiply 0.9 0.8 -> 0.72
multiply 0.9 -0 -> -0.0
multiply 654321 654321 -> 4.28135971E+11
next-minus 1 -> 0.999999999
next-minus 1E-1007 -> 0E-1007
next-minus -1.00000003 -> -1.00000004
next-minus Infinity -> 9.99999999E+999
next-plus 1 -> 1.00000001
next-plus -1E-1007 -> -0E-1007
next-plus -1.00000003 -> -1.00000002
next-plus -Infinity -> -9.99999999E+999
next-toward 1 2 -> 1.00000001
next-toward -1E-1007 1 -> -0E-1007
next-toward -1.00000003 0 -> -1.00000002
next-toward 1 0 -> 0.999999999
next-toward 1E-1007 -100 -> 0E-1007
next-toward -1.00000003 -10 -> -1.00000004
next-toward 0.00 -0.0000 -> -0.00
power 2 3 -> 8
power -2 3 -> -8
power 2 -3 -> 0.125
power 1.7 8 -> 69.7575744
power 10 0.301029996 -> 2.00000000
power Infinity -1 -> 0
power Infinity 0 -> 1
power Infinity 1 -> Infinity
power -Infinity -1 -> -0
power -Infinity 0 -> 1
power -Infinity 1 -> -Infinity
power -Infinity 2 -> Infinity
power 0 0 -> NaN
quantize 2.17 0.001 -> 2.170
quantize 2.17 0.01 -> 2.17
quantize 2.17 0.1 -> 2.2
quantize 2.17 1e+0 -> 2
quantize 2.17 1e+1 -> 0E+1
quantize -Inf Infinity -> -Infinity
quantize 2 Infinity -> NaN
quantize -0.1 1 -> -0
quantize -0 1e+5 -> -0E+5
quantize +35236450.6 1e-2 -> NaN
quantize -35236450.6 1e-2 -> NaN
quantize 217 1e-1 -> 217.0
quantize 217 1e+0 -> 217
quantize 217 1e+1 -> 2.2E+2
quantize 217 1e+2 -> 2E+2
reduce 2.1 -> 2.1
reduce -2.0 -> -2
reduce 1.200 -> 1.2
reduce -120 -> -1.2E+2
reduce 120.00 -> 1.2E+2
reduce 0.00 -> 0
remainder 2.1 3 -> 2.1
remainder 10 3 -> 1
remainder -10 3 -> -1
remainder 10.2 1 -> 0.2
remainder 10 0.3 -> 0.1
remainder 3.6 1.3 -> 1.0
remainder-near 2.1 3 -> -0.9
remainder-near 10 6 -> -2
remainder-near 10 3 -> 1
remainder-near -10 3 -> -1
remainder-near 10.2 1 -> 0.2
remainder-near 10 0.3 -> 0.1
remainder-near 3.6 1.3 -> -0.3
round-to-integral-exact 2.1 -> 2
round-to-integral-exact 100 -> 100
round-to-integral-exact 100.0 -> 100
round-to-integral-exact 101.5 -> 102
round-to-integral-exact -101.5 -> -102
round-to-integral-exact 10E+5 -> 1.0E+6
round-to-integral-exact 7.89E+77 -> 7.89E+77
round-to-integral-exact -Inf -> -Infinity
square-root 0 -> 0
square-root -0 -> -0
square-root 0.39 -> 0.62449980
square-root 100 -> 10
square-root 1 -> 1
square-root 1.0 -> 1.0
square-root 1.00 -> 1.0
square-root 7 -> 2.64575131
square-root 10 -> 3.16227766
and 0 0 -> 0
and 0 1 -> 0
and 1 0 -> 0
and 1 1 -> 1
and 1100 1010 -> 1000
and 1111 10 -> 10
canonical 2.50 -> 2.50
class Infinity -> +Infinity
class 1E-10 -> +Normal
class 2.50 -> +Normal
class 0.1E-999 -> +Subnormal
class 0 -> +Zero
class -0 -> -Zero
class -0.1E-999 -> -Subnormal
class -1E-10 -> -Normal
class -2.50 -> -Normal
class -Infinity -> -Infinity
class NaN -> NaN
class -NaN -> NaN
class sNaN -> sNaN
compare-total 12.73 127.9 -> -1
compare-total -127 12 -> -1
compare-total 12.30 12.3 -> -1
compare-total 12.30 12.30 -> 0
compare-total 12.3 12.300 -> 1
compare-total 12.3 NaN -> -1
copy 2.1 -> 2.1
copy -1.00 -> -1.00
copy-abs 2.1 -> 2.1
copy-abs -100 -> 100
copy-negate 101.5 -> -101.5
copy-negate -101.5 -> 101.5
copy-sign 1.50 7.33 -> 1.50
copy-sign -1.50 7.33 -> 1.50
copy-sign 1.50 -7.33 -> -1.50
copy-sign -1.50 -7.33 -> -1.50
invert 0 -> 111111111
invert 1 -> 111111110
invert 111111111 -> 0
invert 101010101 -> 10101010
is-canonical 2.50 -> 1
is-finite 2.50 -> 1
is-finite -0.3 -> 1
is-finite 0 -> 1
is-finite Inf -> 0
is-finite NaN -> 0
is-infinite 2.50 -> 0
is-infinite -Inf -> 1
is-infinite NaN -> 0
is-NaN 2.50 -> 0
is-NaN NaN -> 1
is-NaN -sNaN -> 1
is-normal 2.50 -> 1
is-normal 0.1E-999 -> 0
is-normal 0.00 -> 0
is-normal -Inf -> 0
is-normal NaN -> 0
is-qNaN 2.50 -> 0
is-qNaN NaN -> 1
is-qNaN sNaN -> 0
is-signed 2.50 -> 0
is-signed -12 -> 1
is-signed -0 -> 1
is-sNaN 2.50 -> 0
is-sNaN NaN -> 0
is-sNaN sNaN -> 1
is-subnormal 2.50 -> 0
is-subnormal 0.1E-999 -> 1
is-subnormal 0.00 -> 0
is-subnormal -Inf -> 0
is-subnormal NaN -> 0
is-zero 0 -> 1
is-zero 2.50 -> 0
is-zero -0E+2 -> 1
logb 250 -> 2
logb 2.50 -> 0
logb 0.03 -> -2
logb 0 -> -Infinity
or 0 0 -> 0
or 0 1 -> 1
or 1 0 -> 1
or 1 1 -> 1
or 1100 1010 -> 1110
or 1110 10 -> 1110
radix -> 10
rotate 34 8 -> 400000003
rotate 12 9 -> 12
rotate 123456789 -2 -> 891234567
rotate 123456789 0 -> 123456789
rotate 123456789 +2 -> 345678912
samequantum 2.17 0.001 -> 0
samequantum 2.17 0.01 -> 1
samequantum 2.17 0.1 -> 0
samequantum 2.17 1 -> 0
samequantum Inf -Inf -> 1
samequantum NaN NaN -> 1
scaleb 7.50 -2 -> 0.0750
scaleb 7.50 0 -> 7.50
scaleb 7.50 3 -> 7.50E+3
shift 34 8 -> 400000000
shift 12 9 -> 0
shift 123456789 -2 -> 1234567
shift 123456789 0 -> 123456789
shift 123456789 +2 -> 345678900
xor 0 0 -> 0
xor 0 1 -> 1
xor 1 0 -> 1
xor 1 1 -> 0
xor 1100 1010 -> 110
xor 1111 10 -> 1101
";

#[test]
fn worked_examples() {
    let mut n = 0;
    let mut wrong = vec![];
    for line in EXAMPLES.lines().filter(|l| !l.is_empty()) {
        let (call, want) = line.split_once("->").unwrap();
        let got = case(context(), call).0;
        n += 1;
        // The document drops a digit here. Its own rule requires an inexact
        // root to have exactly nine, and the published vectors agree.
        let want = match line {
            "square-root 0.39 -> 0.62449980" => "0.624499800",
            _ => want.trim(),
        };
        if got != want {
            wrong.push(format!("{line}, got {got}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_eq!(n, 265);
}

#[test]
fn to_scientific_string() {
    for (neg, coefficient, exponent, want) in [
        (false, 123, 0, "123"),
        (true, 123, 0, "-123"),
        (false, 123, 1, "1.23E+3"),
        (false, 123, 3, "1.23E+5"),
        (false, 123, -1, "12.3"),
        (false, 123, -5, "0.00123"),
        (false, 123, -10, "1.23E-8"),
        (true, 123, -12, "-1.23E-10"),
        (false, 0, 0, "0"),
        (false, 0, -2, "0.00"),
        (false, 0, 2, "0E+2"),
        (true, 0, 0, "-0"),
        (false, 5, -6, "0.000005"),
        (false, 50, -7, "0.0000050"),
        (false, 5, -7, "5E-7"),
    ] {
        let x = Decimal::from_parts(neg, (coefficient as u32).into(), exponent).unwrap();
        assert_eq!(x.to_string(), want);
        // The mapping is one-to-one, so reading it back recovers the triad.
        assert!(d(want).total_cmp(&x).is_eq(), "{want}");
    }
    for s in ["Infinity", "-Infinity", "NaN", "NaN123", "-sNaN"] {
        assert_eq!(d(s).to_string(), s);
    }
}

#[test]
fn to_engineering_string() {
    for (neg, coefficient, exponent, want) in [
        (false, 123, 1, "1.23E+3"),
        (false, 123, 3, "123E+3"),
        (false, 123, -10, "12.3E-9"),
        (true, 123, -12, "-123E-12"),
        (false, 7, -7, "700E-9"),
        (false, 7, 1, "70"),
        (false, 0, 1, "0.00E+3"),
        // The remaining residues of the exponent of a zero.
        (false, 0, 2, "0.0E+3"),
        (false, 0, 3, "0E+3"),
        (false, 0, -7, "0.0E-6"),
        (false, 0, -8, "0.00E-6"),
        (false, 0, -9, "0E-9"),
    ] {
        let x = Decimal::from_parts(neg, (coefficient as u32).into(), exponent).unwrap();
        assert_eq!(x.to_engineering_string(), want);
        if coefficient == 0 {
            assert!(d(want).same_quantum(&x), "{want}");
        }
    }
}

#[test]
fn to_number() {
    for (s, neg, coefficient, exponent) in [
        ("0", false, 0, 0),
        ("0.00", false, 0, -2),
        ("123", false, 123, 0),
        ("-123", true, 123, 0),
        ("1.23E3", false, 123, 1),
        ("1.23E+3", false, 123, 1),
        ("12.3E+7", false, 123, 6),
        ("12.0", false, 120, -1),
        ("12.3", false, 123, -1),
        ("0.00123", false, 123, -5),
        ("-1.23E-12", true, 123, -14),
        ("1234.5E-4", false, 12345, -5),
        ("-0", true, 0, 0),
        ("-0.00", true, 0, -2),
        ("0E+7", false, 0, 7),
        ("-0E-7", true, 0, -7),
        // Numeric string syntax.
        ("12", false, 12, 0),
        ("-76", true, 76, 0),
        ("12.70", false, 1270, -2),
        ("+0.003", false, 3, -3),
        ("017.", false, 17, 0),
        (".5", false, 5, -1),
        ("4E+9", false, 4, 9),
        ("0.73e-7", false, 73, -9),
    ] {
        let mut c = context();
        let x = c.parse(s);
        let want = Decimal::from_parts(neg, (coefficient as u32).into(), exponent).unwrap();
        assert!(x.total_cmp(&want).is_eq(), "{s} {x}");
        assert_eq!(c.status(), Status::EMPTY, "{s}");
    }
    for (s, want) in [
        ("inf", "Infinity"),
        ("+inFiniTy", "Infinity"),
        ("-Infinity", "-Infinity"),
        ("NaN", "NaN"),
        ("-NAN", "-NaN"),
        ("SNaN", "sNaN"),
        ("NaN8275", "NaN8275"),
        ("NaN0", "NaN"),
        ("sNaN0012", "sNaN12"),
    ] {
        let mut c = context();
        assert_eq!(c.parse(s).to_string(), want);
        assert_eq!(c.status(), Status::EMPTY, "{s}");
    }
}

#[test]
fn conversion_syntax() {
    for s in [
        "Fred",
        "",
        ".",
        "+",
        "-",
        "+.",
        "-.",
        " 1",
        "1 ",
        "1 2",
        "1..2",
        "1.2.3",
        "1E",
        "1E+",
        "1E-",
        "E1",
        ".E1",
        "1E1.0",
        "1E+-1",
        "1E1E1",
        "--1",
        "+-1",
        "1-",
        "1_000",
        "0x1",
        "Infinit",
        "Infinity1",
        "Inf ",
        "NaNx",
        "NaN1.5",
        "NaN-1",
        "NaN1E1",
        "qNaN",
        "\u{661}",
        "1\u{0}",
    ] {
        let mut c = context().with_traps(Status::INVALID_OPERATION);
        assert_eq!(c.parse(s).to_string(), "NaN", "{s:?}");
        // The condition signals invalid-operation, so that trap sees it.
        assert_eq!(
            c.status(),
            Status::CONVERSION_SYNTAX | Status::INVALID_OPERATION
        );
        assert_eq!(c.check(), Err(Status::INVALID_OPERATION));
        assert!(s.parse::<Decimal>().is_err());
    }
}

/// The syntax does not limit the digits of an exponent. The conversion
/// overflows or underflows as if an arithmetic operation had taken place.
#[test]
fn exponents_of_any_length() {
    let long = "9".repeat(400);
    for e in ["9223372036854775807", "9223372036854775808", &long] {
        for (c, tiny, top) in [
            (context(), "0E-1007", "0E+999"),
            (Context::DECIMAL64, "0E-398", "0E+369"),
            (
                Context::DEFAULT,
                "0E-1000000000000000014",
                "0E+999999999999999999",
            ),
        ] {
            let parse = |s: String| {
                let mut c = c;
                let z = c.parse(&s);
                (z.to_string(), c.status())
            };
            let over = Status::OVERFLOW | Status::INEXACT | Status::ROUNDED;
            let under = Status::UNDERFLOW
                | Status::SUBNORMAL
                | Status::INEXACT
                | Status::ROUNDED
                | Status::CLAMPED;
            assert_eq!(parse(format!("1E{e}")), ("Infinity".into(), over));
            assert_eq!(parse(format!("-1.5E+{e}")), ("-Infinity".into(), over));
            assert_eq!(parse(format!("0.001E-{e}")), (tiny.into(), under));
            assert_eq!(parse(format!("0E+{e}")), (top.into(), Status::CLAMPED));
            assert_eq!(parse(format!("0E-{e}")), (tiny.into(), Status::CLAMPED));
        }
        // An exact conversion has no context to round into.
        assert!(format!("1E{e}").parse::<Decimal>().is_err());
    }
}

/// Abstract representation of context: the rounding algorithms.
#[test]
fn rounding_algorithms() {
    // Columns follow MODES. The kept digit and the discarded part select the
    // increment independently of the magnitude.
    for (s, want) in [
        ("1.20", [12, 12, 12, 12, 12, 12, 12, 12, 12, 12]),
        ("1.21", [12, 12, 12, 13, 12, 12, 12, 12, 13, 12]),
        ("1.25", [12, 13, 12, 13, 12, 12, 13, 12, 13, 12]),
        ("1.35", [13, 14, 14, 14, 13, 13, 14, 13, 14, 13]),
        ("1.26", [12, 13, 13, 13, 12, 13, 13, 13, 13, 12]),
        ("1.250001", [12, 13, 13, 13, 12, 13, 13, 13, 13, 12]),
        ("1.249999", [12, 12, 12, 13, 12, 12, 12, 12, 13, 12]),
        ("1.01", [10, 10, 10, 11, 10, 10, 10, 10, 11, 11]),
        ("1.51", [15, 15, 15, 16, 15, 15, 15, 15, 16, 16]),
        ("1.99", [19, 20, 20, 20, 19, 20, 20, 20, 20, 19]),
    ] {
        for (r, n) in MODES.into_iter().zip(want) {
            let mut c = Context::new(2).unwrap().with_rounding(r);
            assert_eq!(c.plus(&d(s)), Decimal::new(n, 1), "{s} {r:?}");
            let inexact = !s.ends_with('0');
            assert!(c.status().contains(Status::ROUNDED));
            assert_eq!(c.status().contains(Status::INEXACT), inexact);
            // Ceilings and floors exchange roles for a negative number.
            let r = match r {
                Rounding::Ceiling => Rounding::Floor,
                Rounding::Floor => Rounding::Ceiling,
                Rounding::HalfCeiling => Rounding::HalfFloor,
                Rounding::HalfFloor => Rounding::HalfCeiling,
                r => r,
            };
            let mut c = Context::new(2).unwrap().with_rounding(r);
            assert_eq!(c.minus(&d(s)), Decimal::new(-n, 1), "-{s} {r:?}");
        }
    }
    // A carry out of the coefficient removes its last zero.
    let mut c = Context::new(3).unwrap();
    assert_eq!(c.plus(&d("99.96")).to_string(), "100");
    assert_eq!(c.plus(&d("9996")).to_string(), "1.00E+4");
}

/// Default contexts.
#[test]
fn default_contexts() {
    let c = Context::BASIC;
    assert_eq!((c.precision(), c.rounding), (9, Rounding::HalfUp));
    assert_eq!(c.status(), Status::EMPTY);
    assert_eq!(
        !c.traps,
        Status::INEXACT | Status::ROUNDED | Status::SUBNORMAL | Status::LOST_DIGITS
    );
    for (c, digits, emax) in [
        (Context::DECIMAL32, 7, 96),
        (Context::DECIMAL64, 16, 384),
        (Context::DECIMAL128, 34, 6144),
    ] {
        let c = c.with_traps(Status::EMPTY);
        assert_eq!((c.precision(), c.rounding), (digits, Rounding::HalfEven));
        assert_eq!(c.exponents(), (1 - emax, emax));
        assert_eq!((c.status(), c.traps), (Status::EMPTY, Status::EMPTY));
    }
}

/// Flags are set by a signal and reset only by explicit action. Traps select
/// conditions without changing the defined result.
#[test]
fn flags_and_traps() {
    let mut c = context().with_traps(Status::DIVISION_BY_ZERO);
    assert_eq!(c.div(&d("1"), &d("3")), d("0.333333333"));
    let f = Status::INEXACT | Status::ROUNDED;
    assert_eq!(c.status(), f);
    assert_eq!(c.add(&d("1"), &d("1")), d("2"));
    assert_eq!(c.status(), f);
    assert_eq!(c.check(), Ok(()));
    assert_eq!(c.div(&d("1"), &d("0")), Decimal::INFINITY);
    assert_eq!(c.status(), f | Status::DIVISION_BY_ZERO);
    assert_eq!(c.check(), Err(Status::DIVISION_BY_ZERO));
    assert_eq!(c.clear_status(), f | Status::DIVISION_BY_ZERO);
    assert_eq!(c.status(), Status::EMPTY);
}

/// Arithmetic operation rules: NaN operands.
#[test]
fn nan_propagation() {
    let invalid = Status::INVALID_OPERATION;
    let run = |s: &str| case(context(), s);
    let is = |z: &str, f| (z.to_string(), f);
    for op in UNARY {
        assert_eq!(run(&format!("{op} NaN")), is("NaN", Status::EMPTY), "{op}");
        assert_eq!(
            run(&format!("{op} -NaN12")),
            is("-NaN12", Status::EMPTY),
            "{op}"
        );
        assert_eq!(run(&format!("{op} -sNaN12")), is("-NaN12", invalid), "{op}");
    }
    for op in BINARY {
        let quiet = if op == "compare-signal" {
            invalid
        } else {
            Status::EMPTY
        };
        for (args, z, f) in [
            ("NaN1 2", "NaN1", quiet),
            ("2 -NaN1", "-NaN1", quiet),
            ("NaN1 Infinity", "NaN1", quiet),
            ("-Infinity NaN1", "NaN1", quiet),
            ("NaN1 NaN2", "NaN1", quiet),
            // A signaling NaN takes precedence in either position.
            ("sNaN1 NaN2", "NaN1", invalid),
            ("NaN1 -sNaN2", "-NaN2", invalid),
            ("sNaN1 sNaN2", "NaN1", invalid),
            ("sNaN1 2", "NaN1", invalid),
            ("2 sNaN1", "NaN1", invalid),
        ] {
            assert_eq!(run(&format!("{op} {args}")), is(z, f), "{op} {args}");
        }
    }
    for op in ["max", "min", "max-magnitude", "min-magnitude"] {
        for (args, z, f) in [
            ("NaN1 2", "2", Status::EMPTY),
            ("-Infinity NaN1", "-Infinity", Status::EMPTY),
            ("NaN1 -NaN2", "NaN1", Status::EMPTY),
            ("2 sNaN1", "NaN1", invalid),
            ("NaN1 sNaN2", "NaN2", invalid),
        ] {
            assert_eq!(run(&format!("{op} {args}")), is(z, f), "{op} {args}");
        }
    }
    for (args, z, f) in [
        ("NaN1 2 3", "NaN1", Status::EMPTY),
        ("1 2 -NaN3", "-NaN3", Status::EMPTY),
        ("NaN1 NaN2 sNaN3", "NaN3", invalid),
        ("sNaN1 0 sNaN3", "NaN1", invalid),
        // The failed multiplication never reaches the addition.
        ("0 Infinity NaN3", "NaN", invalid),
        ("-Infinity 0 sNaN3", "NaN", invalid),
    ] {
        assert_eq!(
            run(&format!("fused-multiply-add {args}")),
            is(z, f),
            "{args}"
        );
    }
    // Logical operations accept no special values at all.
    for op in ["and", "or", "xor"] {
        for args in ["NaN1 1", "1 sNaN1", "Infinity 1"] {
            assert_eq!(
                run(&format!("{op} {args}")),
                is("NaN", invalid),
                "{op} {args}"
            );
        }
    }
    assert_eq!(run("invert NaN1"), is("NaN", invalid));
    // Diagnostics keep the low digits that fit, one fewer when clamped.
    assert_eq!(run("plus NaN12345678901").0, "NaN345678901");
    assert_eq!(
        case(context().with_clamp(true), "plus NaN345678901").0,
        "NaN45678901"
    );
}

/// Miscellaneous operations that are quiet and unaffected by context.
#[test]
fn quiet_operations() {
    let tiny = Context::new(1).unwrap().with_exponents(0, 0).unwrap();
    for op in QUIET {
        let binary = matches!(
            op,
            "compare-total" | "compare-total-magnitude" | "copy-sign" | "samequantum"
        );
        for x in [
            "sNaN123",
            "-NaN",
            "123456789012",
            "-1E-5000",
            "Infinity",
            "-0",
        ] {
            let line = if binary {
                format!("{op} {x} -sNaN1")
            } else {
                format!("{op} {x}")
            };
            assert_eq!(case(tiny, &line).1, Status::EMPTY, "{line}");
            if !matches!(op, "class" | "is-normal" | "is-subnormal") {
                assert_eq!(case(tiny, &line).0, case(context(), &line).0);
            }
        }
    }
}

/// Arithmetic operation rules: the only ways to produce a negative zero.
#[test]
fn negative_zero() {
    let floor = context().with_rounding(Rounding::Floor);
    let tiny = context().with_rounding(Rounding::Down);
    for (c, line, want) in [
        (tiny, "multiply -1E-999 1E-10", "-0E-1007"),
        (context(), "add -0 -0", "-0"),
        (context(), "subtract -0 0", "-0"),
        (context(), "add -0 0", "0"),
        (context(), "add 0 -0", "0"),
        (context(), "subtract 1 1", "0"),
        (context(), "add -1.0 1", "0.0"),
        (floor, "subtract 1 1", "-0"),
        (floor, "add -1.0 1", "-0.0"),
        (floor, "add 0 -0", "-0"),
        (floor, "add 0 0", "0"),
        (floor, "plus -0", "-0"),
        (floor, "minus 0", "-0"),
        (floor, "fused-multiply-add 2 3 -6", "-0"),
        (context(), "plus -0.0", "0.0"),
        (context(), "minus 0", "0"),
        (context(), "abs -0", "0"),
        (context(), "multiply -0 5", "-0"),
        (context(), "multiply -0 -5", "0"),
        (context(), "divide 0 -5", "-0"),
        (context(), "power -0 3", "-0"),
        (context(), "power -0 2", "0"),
        (context(), "power -Infinity -3", "-0"),
        (context(), "power -Infinity -2", "0"),
        (context(), "quantize -0.4 1", "-0"),
        (context(), "round-to-integral-value -0.4", "-0"),
        (context(), "round-to-integral-exact -0.4", "-0"),
        (context(), "square-root -0", "-0"),
        (context(), "square-root -0E-7", "-0.0000"),
        (context(), "max -0 -1", "-0"),
        (context(), "max-magnitude -0 0", "0"),
        (context(), "min 0 -0", "-0"),
        (context(), "min-magnitude -0 1", "-0"),
        (context(), "next-plus -1E-1007", "-0E-1007"),
        (context(), "next-toward 0 -0", "-0"),
        (context(), "reduce -0.00", "-0"),
        (context(), "remainder -4 2", "-0"),
        (context(), "remainder-near -4 2", "-0"),
        (context(), "divide-integer -1 2", "-0"),
    ] {
        assert_eq!(case(c, line).0, want, "{line} {:?}", c.rounding);
    }
}

/// Exceptional conditions: result and complete set of conditions.
#[test]
fn exceptional_conditions() {
    let invalid = Status::INVALID_OPERATION;
    let impossible = invalid | Status::DIVISION_IMPOSSIBLE;
    let undefined = invalid | Status::DIVISION_UNDEFINED;
    let rounded = Status::ROUNDED | Status::INEXACT;
    let overflow = rounded | Status::OVERFLOW;
    let underflow = rounded | Status::UNDERFLOW | Status::SUBNORMAL;
    for (line, want, flags) in [
        // Clamped.
        ("add 0E+1500 0E+1500", "0E+999", Status::CLAMPED),
        ("multiply 0E-900 0E-900", "0E-1007", Status::CLAMPED),
        ("divide 1 Infinity", "0E-1007", Status::CLAMPED),
        // Division by zero.
        ("divide 1 0", "Infinity", Status::DIVISION_BY_ZERO),
        ("divide -1 0", "-Infinity", Status::DIVISION_BY_ZERO),
        ("divide -1 -0", "Infinity", Status::DIVISION_BY_ZERO),
        ("divide-integer 1 -0", "-Infinity", Status::DIVISION_BY_ZERO),
        ("logb 0", "-Infinity", Status::DIVISION_BY_ZERO),
        // Dividing an infinity by zero is exact.
        ("divide Infinity 0", "Infinity", Status::EMPTY),
        ("divide-integer -Infinity 0", "-Infinity", Status::EMPTY),
        // The power section calls this result exact.
        ("power 0 -1", "Infinity", Status::EMPTY),
        ("power -0 -1", "-Infinity", Status::EMPTY),
        // Division impossible.
        ("divide-integer 10000000000 3", "NaN", impossible),
        ("divide-integer 1E+9 1", "NaN", impossible),
        ("remainder 1E+9 1", "NaN", impossible),
        ("remainder-near 1E+9 1", "NaN", impossible),
        // The nearest quotient has one more digit than the truncated one.
        ("divide-integer 999999999.6 1", "999999999", Status::EMPTY),
        ("remainder 999999999.6 1", "0.6", Status::EMPTY),
        ("remainder-near 999999999.6 1", "NaN", impossible),
        // Division undefined.
        ("divide 0 0", "NaN", undefined),
        ("divide -0 0E+5", "NaN", undefined),
        ("divide-integer 0 0", "NaN", undefined),
        ("remainder 0 0", "NaN", undefined),
        ("remainder-near 0 0", "NaN", undefined),
        // Invalid operation.
        ("add Infinity -Infinity", "NaN", invalid),
        ("subtract Infinity Infinity", "NaN", invalid),
        ("add Infinity Infinity", "Infinity", Status::EMPTY),
        ("multiply 0 -Infinity", "NaN", invalid),
        ("multiply Infinity 0E-5", "NaN", invalid),
        ("fused-multiply-add 0 Infinity 1", "NaN", invalid),
        ("fused-multiply-add 2 Infinity -Infinity", "NaN", invalid),
        ("divide Infinity -Infinity", "NaN", invalid),
        ("divide-integer Infinity Infinity", "NaN", invalid),
        ("remainder 1 0", "NaN", invalid),
        ("remainder-near 1 0", "NaN", invalid),
        ("remainder Infinity 1", "NaN", invalid),
        ("remainder-near -Infinity 1", "NaN", invalid),
        ("remainder 1 Infinity", "1", Status::EMPTY),
        ("quantize Infinity 1", "NaN", invalid),
        ("quantize 1 -Infinity", "NaN", invalid),
        ("quantize 1 1E-1008", "NaN", invalid),
        ("quantize 0 1E+1000", "NaN", invalid),
        ("quantize 1234567890 1", "NaN", invalid),
        ("ln -1", "NaN", invalid),
        ("log10 -1E-5", "NaN", invalid),
        ("ln -Infinity", "NaN", invalid),
        ("ln -0", "-Infinity", Status::EMPTY),
        ("log10 -0", "-Infinity", Status::EMPTY),
        ("square-root -1", "NaN", invalid),
        ("square-root -Infinity", "NaN", invalid),
        ("power 0 0", "NaN", invalid),
        ("power -2 0.5", "NaN", invalid),
        ("power -2 Infinity", "NaN", invalid),
        ("power -Infinity Infinity", "NaN", invalid),
        ("power -Infinity 0.5", "NaN", invalid),
        ("rotate 1 10", "NaN", invalid),
        ("rotate 1 1.0", "NaN", invalid),
        ("rotate 1 1E+0", "10", Status::EMPTY),
        ("shift 1 -10", "NaN", invalid),
        ("shift 1 Infinity", "NaN", invalid),
        ("shift Infinity 1", "Infinity", Status::EMPTY),
        ("scaleb 1 2016", "Infinity", overflow),
        ("scaleb 1 2017", "NaN", invalid),
        ("scaleb 1 -2016", "0E-1007", underflow | Status::CLAMPED),
        ("scaleb 1 -2017", "NaN", invalid),
        ("scaleb 1 1E+1", "NaN", invalid),
        ("scaleb Infinity 1.5", "NaN", invalid),
        ("and 12 1", "NaN", invalid),
        ("or -1 1", "NaN", invalid),
        ("xor 1.0 1", "NaN", invalid),
        ("invert 1E+1", "NaN", invalid),
        // Overflow, including a carry during rounding.
        ("multiply 9E+999 10", "Infinity", overflow),
        ("add 9.99999999E+999 5E+990", "Infinity", overflow),
        ("minus 1E+1000", "-Infinity", overflow),
        ("exp 1E+5", "Infinity", overflow),
        // Subnormal alone when exact.
        ("divide 1E-999 10", "1E-1000", Status::SUBNORMAL),
        ("plus 1E-1007", "1E-1007", Status::SUBNORMAL),
        // Rounded but exact: the discarded digit is a zero.
        (
            "plus 1.0E-1007",
            "1E-1007",
            Status::SUBNORMAL | Status::ROUNDED,
        ),
        ("plus 1.0000000000", "1.00000000", Status::ROUNDED),
        // Underflow, to a subnormal, to zero and up to the least normal.
        ("divide 1E-1000 3", "3.333333E-1001", underflow),
        ("divide 1E-1007 3", "0E-1007", underflow | Status::CLAMPED),
        ("plus 9.999999999E-1000", "1.00000000E-999", underflow),
        ("exp -1E+5", "0E-1007", underflow | Status::CLAMPED),
        // Quantize never raises Underflow.
        (
            "quantize 1.5E-1005 1E-1005",
            "2E-1005",
            rounded | Status::SUBNORMAL,
        ),
        // The integral value operation is quiet, the exact one is not.
        ("round-to-integral-value 1.5", "2", Status::EMPTY),
        ("round-to-integral-exact 1.5", "2", rounded),
        ("round-to-integral-exact 1.0", "1", Status::ROUNDED),
        // Neighbors raise no flags. Next-toward does.
        ("next-plus 9.99999999E+999", "Infinity", Status::EMPTY),
        ("next-minus 1E-999", "9.9999999E-1000", Status::EMPTY),
        ("next-toward 9.99999999E+999 Infinity", "Infinity", overflow),
        ("next-toward 1E-999 0", "9.9999999E-1000", underflow),
        ("next-toward 0 1", "1E-1007", underflow),
        (
            "next-toward 1E-1007 0",
            "0E-1007",
            underflow | Status::CLAMPED,
        ),
        ("next-toward 1 2", "1.00000001", Status::EMPTY),
        ("next-toward 1.0 1", "1.0", Status::EMPTY),
    ] {
        assert_eq!(case(context(), line), (want.into(), flags), "{line}");
    }
    // Clamped, when a large normal number is folded down to fit.
    assert_eq!(
        case(context().with_clamp(true), "plus 1E+999"),
        ("1.00000000E+999".into(), Status::CLAMPED)
    );
    // Insufficient storage may be reported apart from invalid operation.
    let huge = Context::new(200_000).unwrap();
    assert_eq!(
        case(huge, "exp 1"),
        ("NaN".into(), Status::INSUFFICIENT_STORAGE)
    );
    // Wide exponent bounds by themselves do not exhaust the workspace.
    let wide = Context::new(9).unwrap();
    assert_eq!(case(wide, "exp 1"), ("2.71828183".into(), rounded));
}

/// The overflow result depends on the rounding mode and the sign.
#[test]
fn overflow_by_rounding_mode() {
    for (r, positive, negative) in [
        (Rounding::HalfUp, true, true),
        (Rounding::HalfEven, true, true),
        (Rounding::HalfDown, true, true),
        (Rounding::HalfCeiling, true, true),
        (Rounding::HalfFloor, true, true),
        (Rounding::Up, true, true),
        (Rounding::Down, false, false),
        (Rounding::ZeroFiveUp, false, false),
        (Rounding::Ceiling, true, false),
        (Rounding::Floor, false, true),
    ] {
        for (line, sign, infinite) in [
            ("multiply 9E+999 9", "", positive),
            ("multiply 9E+999 -9", "-", negative),
            ("scaleb 1 1000", "", positive),
            ("fused-multiply-add -9E+999 9 -1", "-", negative),
        ] {
            let value = if infinite {
                "Infinity"
            } else {
                "9.99999999E+999"
            };
            assert_eq!(
                case(context().with_rounding(r), line),
                (
                    format!("{sign}{value}"),
                    Status::OVERFLOW | Status::INEXACT | Status::ROUNDED
                ),
                "{line} {r:?}"
            );
        }
    }
}

/// Exp, ln, log10 and square-root round half-even in every context.
#[test]
fn functions_ignore_the_rounding_mode() {
    for line in [
        "exp 1",
        "exp -1",
        "exp 2",
        "ln 2",
        "ln 3",
        "ln 0.9",
        "log10 2",
        "log10 7",
        "square-root 2",
        "square-root 3",
        "exp 5E-10",
        "exp 1E+5",
        "exp -1E+5",
    ] {
        let want = case(context().with_rounding(Rounding::HalfEven), line);
        for r in MODES {
            assert_eq!(case(context().with_rounding(r), line), want, "{line} {r:?}");
        }
    }
    // Even an exact power of ten, when its logarithm has too many digits.
    for (precision, line, want) in [
        (1, "log10 1E+15", "2E+1"),
        (1, "log10 1E+25", "2E+1"),
        (1, "log10 1E-14", "-1E+1"),
        (2, "log10 1E+101", "1.0E+2"),
        (2, "log10 1000E+302", "3.0E+2"),
        (3, "log10 1E+101", "101"),
    ] {
        for r in MODES {
            let c = Context::new(precision).unwrap().with_rounding(r);
            assert_eq!(case(c, line).0, want, "{line} {r:?}");
        }
    }
}

/// A result just past a midpoint needs more than a fixed number of guard
/// digits. The exponential of t is 1 + t + t²/2 + …, slightly above the tie.
/// The logarithm of 1 − t is −t − t²/2 − …, slightly beyond it.
#[test]
fn functions_near_a_midpoint() {
    for p in [2, 9, 16, 33, 34, 50, 100, 400] {
        let c = Context::new(p).unwrap();
        let zeros = "0".repeat(p - 2);
        let above = format!("1.{zeros}1");
        assert_eq!(case(c, &format!("exp 5E-{p}")).0, above, "{p}");
        let nines = "9".repeat(p - 1);
        assert_eq!(
            case(c, &format!("ln 0.{nines}")).0,
            format!("-1.{zeros}1E-{}", p - 1)
                .parse::<Decimal>()
                .unwrap()
                .to_string(),
            "{p}"
        );
    }
    // A subnormal result rounds at Etiny, here ahead of the precision.
    let c = Context::new(80).unwrap().with_exponents(-41, 41).unwrap();
    let line = format!("ln 0.{}", "9".repeat(60));
    assert_eq!(c.etiny(), -120);
    assert_eq!(case(c, &line).0, format!("-1.{}1E-60", "0".repeat(59)));
}

/// The result of divide and square-root has the exponent closest to ideal.
#[test]
fn ideal_exponents() {
    for (line, want) in [
        ("divide 1.00 1", "1.00"),
        ("divide 10 1.000", "1E+1"),
        ("divide 1.000 10", "0.100"),
        ("divide 1 8", "0.125"),
        ("divide 2.40 0.8", "3.0"),
        ("divide 0.00 5", "0.00"),
        ("divide 0 5E+3", "0.000"),
        ("square-root 4.00", "2.0"),
        ("square-root 16E+2", "4E+1"),
        ("square-root 1E+1", "3.16227766"),
        ("square-root 0.0625", "0.25"),
        ("square-root 0E+3", "0E+1"),
        ("square-root 0E-3", "0.00"),
        ("power 2.0 3", "8.000"),
        ("power 1.0 0", "1"),
        ("power 1.0 -2", "1"),
        ("remainder 10 6.0", "4.0"),
        ("remainder 10.0 6", "4.0"),
        ("compare-signal 1.0 1", "0"),
    ] {
        assert_eq!(case(context(), line).0, want, "{line}");
    }
}

/// Addition skips the alignment of a distant operand. Its result must equal
/// the exact sum rounded once, on both sides of that threshold.
#[test]
fn distant_addition() {
    let mut exact = Context::UNLIMITED;
    for p in [5, 9, 16, 34, 50] {
        let nines = "9".repeat(p);
        let tie = format!("{}5", "1".repeat(p));
        for x in ["1E+2", "-1.5E+2", "1000E-1", &nines, &tie, "123.456"] {
            for gap in p - 4..=2 * p + 4 {
                for y in ["1", "-1", "5", "-5", "99", "-50000000001"] {
                    let (x, y) = (d(x), d(&format!("{y}E-{gap}")));
                    let sum = exact.add(&x, &y);
                    for r in MODES {
                        let mut a = Context::new(p).unwrap().with_rounding(r);
                        let mut b = a;
                        let (z, w) = (a.add(&x, &y), b.plus(&sum));
                        assert!(z.total_cmp(&w).is_eq(), "{x} {y} {p} {r:?}: {z} {w}");
                        assert_eq!(a.status(), b.status(), "{x} {y} {p} {r:?}");
                    }
                }
            }
        }
    }
}

/// Coefficients of hundreds of digits take different paths through division.
/// Check quotients by multiplying back instead of with a reference value.
#[test]
fn long_division() {
    let digits = |n: usize, seed: usize| {
        (0..n)
            .map(|i| char::from(b'1' + (i * i * 7 + i * seed + seed) as u8 % 9))
            .collect::<String>()
    };
    let mut exact = Context::UNLIMITED;
    for p in [100, 127, 128, 200, 300] {
        for (n, m) in [(40, 40), (60, 50), (150, 45), (45, 150), (180, 120)] {
            let (q, y) = (d(&digits(n, 3)), d(&digits(m, 5)));
            let mut c = Context::new(p).unwrap();
            let x = exact.mul(&q, &y);
            // An exact quotient that fits keeps its ideal exponent.
            let z = c.div(&x, &y);
            if n <= p {
                assert!(z.total_cmp(&q).is_eq(), "{p} {n} {m}");
                assert_eq!(c.clear_status(), Status::EMPTY);
            } else {
                let rounded = c.plus(&q);
                assert!(z.total_cmp(&rounded).is_eq(), "{p} {n} {m}");
            }
            // One more than a multiple. Half a unit in the last place times
            // the divisor bounds the residual.
            let x = exact.add(&x, &Decimal::ONE);
            c.clear_status();
            let z = c.div(&x, &y);
            assert_eq!(c.status(), Status::INEXACT | Status::ROUNDED);
            assert_eq!(z.precision(), p);
            let product = exact.mul(&z, &y);
            let residual = exact.sub(&x, &product).abs();
            let ulp = Decimal::from_parts(false, 1u8.into(), z.exponent()).unwrap();
            let twice = exact.mul(&residual, &Decimal::from(2));
            assert!(twice <= exact.mul(&ulp, &y), "{p} {n} {m}");
        }
    }
}

/// Max and min choose between equal operands by sign, then exponent.
#[test]
fn equal_extrema() {
    for (args, max, min) in [
        ("0 -0", "0", "-0"),
        ("1.0 1", "1", "1.0"),
        ("-1.0 -1", "-1.0", "-1"),
        ("1E+1 10", "1E+1", "10"),
    ] {
        let (x, y) = args.split_once(' ').unwrap();
        for args in [format!("{x} {y}"), format!("{y} {x}")] {
            for (op, want) in [
                ("max", max),
                ("max-magnitude", max),
                ("min", min),
                ("min-magnitude", min),
            ] {
                assert_eq!(
                    case(context(), &format!("{op} {args}")).0,
                    want,
                    "{op} {args}"
                );
            }
        }
    }
    // Without a tie the original sign survives.
    assert_eq!(case(context(), "max-magnitude -3 2").0, "-3");
    assert_eq!(case(context(), "min-magnitude -3 -2").0, "-2");
    // Numerical results round as for plus.
    assert_eq!(case(context(), "max 1.23456789012 1").0, "1.23456789");
}

/// Compare-total defines one sequence over every representation.
///
/// The informal example in the document lists −1.00 before −1 and −0.000
/// before −0. That contradicts its own first rule, which reverses the order
/// of negative numbers. The rule and the published vectors agree.
#[test]
fn total_order() {
    let order = [
        "-NaN456",
        "-NaN",
        "-sNaN9",
        "-sNaN",
        "-Infinity",
        "-127",
        "-1",
        "-1.00",
        "-0E+3",
        "-0",
        "-0.000",
        "0.000",
        "0",
        "0E+3",
        "1.2300",
        "1.23",
        "1E+9",
        "Infinity",
        "sNaN",
        "sNaN9",
        "NaN",
        "NaN456",
    ];
    for (i, x) in order.iter().enumerate() {
        for (j, y) in order.iter().enumerate() {
            let want = (i.cmp(&j) as i8).to_string();
            assert_eq!(case(context(), &format!("compare-total {x} {y}")).0, want);
            let magnitude = |s: &str| s.trim_start_matches('-').to_string();
            let line = format!("compare-total {} {}", magnitude(x), magnitude(y));
            assert_eq!(
                case(context(), &format!("compare-total-magnitude {x} {y}")).0,
                case(context(), &line).0
            );
        }
    }
}

/// Digit operations pad or truncate the coefficient to the precision.
#[test]
fn digit_operations() {
    for (line, want) in [
        ("rotate 1234567890 0", "234567890"),
        ("rotate 1234567890 1", "345678902"),
        ("rotate -1.5 9", "-1.5"),
        ("rotate 7.5 -1", "50000000.7"),
        ("shift 1234567890 -8", "2"),
        ("shift 1234567890 1", "345678900"),
        ("shift -7.5E+3 1", "-7.50E+4"),
        ("and 1111111111 1111111111", "111111111"),
        ("xor 1000000001 0", "1"),
        ("or 0 0", "0"),
        ("invert 1111111111", "0"),
        ("logb 1E+999", "999"),
        ("logb -1E-1007", "-1007"),
        ("logb -Infinity", "Infinity"),
    ] {
        assert_eq!(case(context(), line).0, want, "{line}");
    }
    let one = Context::new(1).unwrap();
    assert_eq!(one.radix().to_string(), "1E+1");
    // The adjusted exponent itself may need rounding.
    assert_eq!(case(one, "logb 1E+123").0, "1E+2");
}

/// Appendix A, the X3.274 subset.
#[test]
fn subset() {
    use numkit::Simplified;
    let base = context();
    for (s, want) in [
        ("0.00", "0"),
        ("-0E+5", "0"),
        ("-1.50", "-1.50"),
        ("1E+3", "1E+3"),
    ] {
        let mut c = base;
        assert_eq!(c.parse_simplified(s).to_string(), want);
        assert_eq!(c.status(), Status::EMPTY);
    }
    for s in ["Infinity", "NaN", "sNaN1", "Fred"] {
        let mut c = base;
        assert_eq!(c.parse_simplified(s).to_string(), "NaN");
        assert_eq!(
            c.status(),
            Status::CONVERSION_SYNTAX | Status::INVALID_OPERATION
        );
    }
    let mut c = base;
    assert!(!c.parse_simplified("1E+99999999999999999999").is_nan());
    assert!(c.status().contains(Status::OVERFLOW));

    let (one, two) = (d("1"), d("2"));
    let run = |op: Simplified<'_>, p: usize| {
        let mut c = Context::new(p).unwrap().with_rounding(Rounding::HalfUp);
        (c.simplified(op).to_string(), c.status())
    };
    // Trailing zeros do not count as lost digits.
    for (s, lost) in [
        ("0.12345", false),
        ("123.45", false),
        ("12345", false),
        ("-12345", false),
        ("12345.0000", false),
        ("1234500000", false),
        ("12345.1", true),
        ("1234500001", true),
    ] {
        let flags = run(Simplified::Plus(&d(s)), 5).1;
        assert_eq!(flags.contains(Status::LOST_DIGITS), lost, "{s}");
    }
    // Positive exponents reduce to zero, quotients and powers are trimmed.
    assert_eq!(run(Simplified::Add(&d("1E+2"), &d("1E+2")), 9).0, "200");
    assert_eq!(run(Simplified::Div(&d("2.400"), &two), 9).0, "1.2");
    assert_eq!(run(Simplified::Pow(&d("2.0"), &two), 9).0, "4");
    // A zero operand returns the other one. Zero to the zero is one.
    assert_eq!(run(Simplified::Add(&d("0.00000"), &two), 9).0, "2");
    assert_eq!(run(Simplified::Sub(&d("0"), &two), 9).0, "-2");
    assert_eq!(run(Simplified::Pow(&d("0"), &d("0")), 9).0, "1");
    assert_eq!(run(Simplified::Sub(&one, &one), 9).0, "0");
    // The first of two equal operands wins.
    assert_eq!(run(Simplified::Max(&d("1.0"), &one), 9).0, "1.0");
    assert_eq!(run(Simplified::Min(&one, &d("1.0")), 9).0, "1");
    // The operation is undefined in the subset.
    assert!(
        run(Simplified::Fma(&one, &one, &one), 9)
            .1
            .contains(Status::INVALID_OPERATION)
    );
}
