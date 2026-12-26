//! Check the model against known words and results worked out by hand.

use core::cmp::Ordering;

use super::{
    Bid32, Bid64, Bid128, Dpd32, Dpd64, Dpd128, MODES, Model, Number, Rounding, Status, U256, Word,
};

/// Read [-]coefficient[e exponent], [-]inf, [-]nan or [-]snan with a payload.
fn number(s: &str) -> Number {
    let (neg, s) = s.strip_prefix('-').map_or((false, s), |s| (true, s));
    let payload = |s: &str| {
        if s.is_empty() {
            U256::ZERO
        } else {
            s.parse().unwrap()
        }
    };
    if s == "inf" {
        return Number::Infinite { neg };
    }
    for (prefix, signaling) in [("snan", true), ("nan", false)] {
        if let Some(s) = s.strip_prefix(prefix) {
            let payload = payload(s);
            return Number::Nan {
                neg,
                signaling,
                payload,
            };
        }
    }
    let (m, e) = s.split_once('e').unwrap_or((s, "0"));
    Number::finite(neg, m.parse::<U256>().unwrap(), e.parse().unwrap())
}

/// Words that the original papers and other implementations document.
#[test]
fn known_words() {
    fn check<W: Word, const B: usize, const L: usize>(m: &Model<B, L>, x: &str, word: u128) {
        let (x, word) = (number(x), U256::from(word));
        assert_eq!(m.encode(x, W::DPD), word, "{x:?}");
        assert_eq!(m.decode(word, W::DPD), x, "{word:x}");
    }
    let m = Bid32::model();
    check::<Dpd32, _, _>(&m, "-750e-2", 0xa230_03d0);
    check::<Dpd32, _, _>(&m, "9999999e90", 0x77f3_fcff);
    check::<Dpd32, _, _>(&m, "1e-101", 1);
    check::<Bid32, _, _>(&m, "1", 0x3280_0001);
    check::<Bid32, _, _>(&m, "9999999e90", 0x77f8_967f);
    for (x, word) in [
        ("inf", 0x7800_0000),
        ("-inf", 0xf800_0000),
        ("nan", 0x7c00_0000),
        ("snan", 0x7e00_0000),
    ] {
        check::<Bid32, _, _>(&m, x, word);
        check::<Dpd32, _, _>(&m, x, word);
    }
    check::<Bid32, _, _>(&m, "-nan999999", 0xfc0f_423f);
    check::<Dpd32, _, _>(&m, "-nan999999", 0xfc03_fcff);
    let m = Bid64::model();
    check::<Dpd64, _, _>(&m, "-750e-2", 0xa230_0000_0000_03d0);
    check::<Bid64, _, _>(&m, "1", 0x31c0_0000_0000_0001);
    check::<Bid64, _, _>(&m, "9999999999999999e369", 0x77fb_86f2_6fc0_ffff);
    let m = Bid128::model();
    check::<Dpd128, _, _>(&m, "-750e-2", 0xa207_8000_0000_0000_0000_0000_0000_03d0);
    check::<Bid128, _, _>(&m, "1", 0x3040_0000_0000_0000_0000_0000_0000_0001);
    // Redundant encodings. A declet ignores two bits beside three large
    // digits, and a binary coefficient of 10^7 is a zero.
    let m = Bid32::model();
    for word in [0xff, 0x1ff, 0x2ff, 0x3ff] {
        let z = m.decode(U256::from(0x2250_0000 | word), true);
        assert_eq!(z, number("999"));
    }
    assert_eq!(m.decode(U256::from(0x6cb8_9680), false), number("0"));
}

/// Results in decimal32, with seven digits and exponents from -101 to 90.
#[test]
fn known_results() {
    use Rounding::{Ceiling, Down, Floor, HalfDown, HalfEven, HalfUp, Up, ZeroFiveUp};
    let m = Bid32::model();
    let ok = Status::EMPTY;
    let (rounded, clamped, tiny) = (Status::ROUNDED, Status::CLAMPED, Status::SUBNORMAL);
    let inexact = rounded | Status::INEXACT;
    let underflow = inexact | tiny | Status::UNDERFLOW;
    let overflow = inexact | Status::OVERFLOW;
    let invalid = Status::INVALID_OPERATION;
    let undefined = invalid | Status::DIVISION_UNDEFINED;
    let impossible = invalid | Status::DIVISION_IMPOSSIBLE;
    for (a, op, b, r, z, flags) in [
        ("12", '+', "700e-2", HalfEven, "1900e-2", ok),
        ("1", '+', "0e-9", HalfEven, "1000000e-6", rounded),
        ("9999999", '+', "5e-1", HalfEven, "1000000e1", inexact),
        ("9999998", '+', "5e-1", HalfEven, "9999998", inexact),
        ("9999998", '+', "5e-1", HalfUp, "9999999", inexact),
        ("9999998", '+', "51e-2", HalfDown, "9999999", inexact),
        // A distant operand of the other sign borrows from a power of ten.
        ("1e90", '-', "1e-101", Down, "9999999e83", inexact),
        ("1e90", '-', "1e-101", HalfEven, "1000000e84", inexact),
        ("1e90", '+', "1e-101", Up, "1000001e84", inexact),
        ("1", '-', "1", Floor, "-0", ok),
        ("1", '-', "1", Ceiling, "0", ok),
        ("-0", '+', "-0e-3", HalfEven, "-0e-3", ok),
        ("9999999e90", '+', "4e89", HalfEven, "9999999e90", inexact),
        ("9999999e90", '+', "5e89", HalfEven, "inf", overflow),
        ("9999999e90", '+', "5e89", Down, "9999999e90", inexact),
        ("9999999e90", '+', "1e90", Down, "9999999e90", overflow),
        ("-9999999e90", '-', "1e90", Ceiling, "-9999999e90", overflow),
        ("-9999999e90", '-', "1e90", Floor, "-inf", overflow),
        (
            "9999999e90",
            '+',
            "1e90",
            ZeroFiveUp,
            "9999999e90",
            overflow,
        ),
        ("inf", '-', "inf", HalfEven, "nan", invalid),
        ("inf", '+', "1", HalfEven, "inf", ok),
        ("1", '-', "nan7", HalfEven, "nan7", ok),
        ("-nan7", '+', "snan8", HalfEven, "nan8", invalid),
        ("120e-2", '*', "3", HalfEven, "360e-2", ok),
        ("1e-101", '*', "1", HalfEven, "1e-101", tiny),
        (
            "1e-101",
            '*',
            "5e-1",
            HalfEven,
            "0e-101",
            underflow | clamped,
        ),
        ("1e-101", '*', "6e-1", HalfEven, "1e-101", underflow),
        ("3e-101", '*', "5e-1", HalfDown, "1e-101", underflow),
        (
            "1000e-50",
            '*',
            "1000e-54",
            HalfEven,
            "1000e-101",
            tiny | rounded,
        ),
        // A carry reaches the normal range. The exact product was tiny.
        (
            "9999999e-54",
            '*',
            "1e-48",
            HalfEven,
            "1000000e-101",
            underflow,
        ),
        ("1e90", '*', "1e6", HalfEven, "1000000e90", clamped),
        ("1e90", '*', "1e7", HalfEven, "inf", overflow),
        ("0e90", '*', "0e90", HalfEven, "0e90", clamped),
        ("0", '*', "-inf", HalfEven, "nan", invalid),
        ("1", '/', "3", HalfEven, "3333333e-7", inexact),
        ("5", '/', "2", HalfEven, "25e-1", ok),
        ("240", '/', "1", HalfEven, "240", ok),
        ("2400", '/', "2e2", HalfEven, "1200e-2", ok),
        ("1", '/', "0", HalfEven, "inf", Status::DIVISION_BY_ZERO),
        ("-0", '/', "0", HalfEven, "nan", undefined),
        ("inf", '/', "-0", HalfEven, "-inf", ok),
        ("1", '/', "-inf", HalfEven, "-0e-101", clamped),
        ("21e-1", '%', "3", HalfEven, "21e-1", ok),
        ("-10", '%', "3", HalfEven, "-1", ok),
        ("-10", '%', "5e-1", HalfEven, "-0e-1", ok),
        ("1e7", '%', "1", HalfEven, "nan", impossible),
        ("1e6", '%', "1", HalfEven, "0", ok),
        ("1", '%', "0", HalfEven, "nan", invalid),
        ("0", '%', "0", HalfEven, "nan", undefined),
        ("1e-101", '%', "inf", HalfEven, "1e-101", tiny),
    ] {
        let label = std::format!("{a} {op} {b} {r:?}");
        let (x, y) = (number(a), number(b));
        let got = match op {
            '+' => m.add(x, y, false, r),
            '-' => m.add(x, y, true, r),
            '*' => m.multiply(x, y, r),
            '/' => m.divide(x, y, r),
            _ => m.remainder(x, y, r),
        };
        assert_eq!(got, (number(z), flags), "{label}");
    }
    for (a, r, z, flags) in [
        ("2", HalfEven, "1414214e-6", inexact),
        ("2", Down, "1414213e-6", inexact),
        ("100", HalfEven, "10", ok),
        ("1e1", Up, "3162278e-6", inexact),
        ("10e-1", HalfEven, "10e-1", ok),
        ("-0e-3", HalfEven, "-0e-2", ok),
        ("-1", HalfEven, "nan", invalid),
    ] {
        assert_eq!(m.sqrt(number(a), r), (number(z), flags), "{a} {r:?}");
    }
    for (a, scale, r, z, flags) in [
        ("217e-2", 1, HalfEven, "22e-1", inexact),
        ("217", 1, HalfEven, "2170e-1", ok),
        ("9999999", 1, HalfEven, "nan", invalid),
        ("0", 101, HalfEven, "0e-101", ok),
        ("0", 102, HalfEven, "nan", invalid),
        ("0", -96, HalfEven, "0e90", clamped),
        ("0", -97, HalfEven, "nan", invalid),
        ("1e90", -92, Up, "100e90", inexact | clamped),
        ("9e90", -91, HalfEven, "10e90", inexact | clamped),
        ("10e-101", 100, HalfEven, "1e-100", rounded | tiny),
        ("4e-101", 100, HalfEven, "0e-100", inexact),
        ("inf", 0, HalfEven, "nan", invalid),
    ] {
        let got = m.quantize(number(a), scale, r);
        assert_eq!(got, (number(z), flags), "{a} {scale} {r:?}");
    }
    for (a, power, z, flags) in [
        ("1e90", 6, "1000000e90", clamped),
        ("1e90", 7, "inf", overflow),
        ("15e-101", -1, "2e-101", underflow),
        ("1", i64::from(i32::MIN), "0e-101", underflow | clamped),
        ("0", i64::from(i32::MAX), "0e90", clamped),
        ("-inf", 1, "-inf", ok),
        ("-snan3", 1, "-nan3", invalid),
    ] {
        let got = m.scaleb(number(a), power, HalfEven);
        assert_eq!(got, (number(z), flags), "{a} {power}");
    }
    for (a, down, up) in [
        ("1", "9999999e-7", "1000001e-6"),
        ("0", "-1e-101", "1e-101"),
        ("1e-101", "0e-101", "2e-101"),
        ("-1e-101", "-2e-101", "-0e-101"),
        ("1000000e-101", "999999e-101", "1000001e-101"),
        ("9999999e90", "9999998e90", "inf"),
        ("inf", "9999999e90", "inf"),
        ("-inf", "-inf", "-9999999e90"),
        ("-snan5", "-nan5", "-nan5"),
    ] {
        assert_eq!(m.neighbor(number(a), true), number(down), "{a}");
        assert_eq!(m.neighbor(number(a), false), number(up), "{a}");
        // The same steps, chosen by the target.
        if !a.contains("nan") {
            for (target, z) in [("-inf", down), ("inf", up)] {
                assert_eq!(m.toward(number(a), number(target)), number(z), "{a}");
            }
        }
    }
    assert_eq!(
        m.toward(number("10e-1"), number("-1")),
        number("9999999e-7")
    );
    assert_eq!(m.toward(number("0e3"), number("-0")), number("-0e3"));
    assert_eq!(m.toward(number("1"), number("nan4")), number("nan4"));
}

/// Three and four operands in decimal32.
#[test]
fn known_products() {
    let m = Bid32::model();
    let (even, ok) = (Rounding::HalfEven, Status::EMPTY);
    let inexact = Status::ROUNDED | Status::INEXACT;
    let invalid = Status::INVALID_OPERATION;
    for (args, z, flags) in [
        // (10^7 - 1)² = 10^14 - 2 × 10^7 + 1.
        (["9999999", "9999999", "-9999998e7", "1"], "1", ok),
        (["9999999", "9999999", "1e7", "1"], "9999999e7", inexact),
        (["9999999", "9999999", "0", "1"], "9999998e7", inexact),
        (["1", "1", "-1", "1"], "0", ok),
        (["inf", "1", "-inf", "2"], "nan", invalid),
        (["0", "inf", "nan3", "1"], "nan", invalid),
        (["2", "nan3", "snan4", "1"], "nan4", invalid),
    ] {
        let [a, b, c, d] = args.map(number);
        assert_eq!(
            m.products([a, b, c, d], false, even),
            (number(z), flags),
            "{args:?}"
        );
        if d == number("1") {
            assert_eq!(m.fused(a, b, c, even), (number(z), flags), "{args:?}");
        }
    }
    let undefined = ["0", "inf", "1", "1"].map(number);
    assert_eq!(m.compare_products(undefined), None);
    for (args, z) in [
        (["9999999", "9999999", "9999998e7", "1"], Ordering::Greater),
        (["-1e90", "1e90", "-1e90", "1e89"], Ordering::Less),
        (["0", "-1", "0", "1"], Ordering::Equal),
        (["-inf", "1", "-1e90", "1e90"], Ordering::Less),
    ] {
        assert_eq!(m.compare_products(args.map(number)), Some(z), "{args:?}");
    }
}

/// Each representation precedes the next in the total order.
#[test]
fn known_order() {
    let m = Bid32::model();
    let all = [
        "-nan5",
        "-nan",
        "-snan5",
        "-snan",
        "-inf",
        "-9999999e90",
        "-1",
        "-10e-1",
        "-1e-101",
        "-0e1",
        "-0",
        "0",
        "0e1",
        "1e-101",
        "10e-1",
        "1",
        "9999999e90",
        "inf",
        "snan",
        "snan5",
        "nan",
        "nan5",
    ];
    for (i, a) in all.iter().enumerate() {
        for (j, b) in all.iter().enumerate() {
            assert_eq!(m.total_order(number(a), number(b)), i.cmp(&j), "{a} {b}");
            let value = m.compare(number(a), number(b));
            if a.contains("nan") || b.contains("nan") {
                assert_eq!(value, None, "{a} {b}");
                continue;
            }
            // Three pairs differ in representation alone.
            let place = |s: &str| {
                match s {
                    "-10e-1" => "-1",
                    "10e-1" => "1",
                    "-0e1" | "-0" | "0e1" => "0",
                    s => s,
                }
                .to_owned()
            };
            let rank = |s: &str| all.iter().position(|x| **x == place(s));
            assert_eq!(value, Some(rank(a).cmp(&rank(b))), "{a} {b}");
        }
    }
}

/// The shortcut for distant operands gives the same result as an addition of
/// aligned integers wherever these still fit.
#[test]
fn distant_operands() {
    let (small, large) = (Bid32::model(), Model::<1024, 16>::new(32));
    let coeffs = [
        1u32, 2, 5, 9, 10, 15, 50, 99, 1_000_000, 5_000_000, 5_000_001, 9_999_999,
    ];
    for x in coeffs {
        for y in coeffs {
            for gap in 0..40 {
                for (e, minus) in [
                    (-101, false),
                    (-101, true),
                    (-20, false),
                    (-20, true),
                    (50, true),
                ] {
                    for r in MODES {
                        let a = Number::finite(false, U256::from(x), e + gap);
                        let b = Number::finite(minus, U256::from(y), e);
                        // Align without looking at the distance.
                        let m = &large;
                        let (p, q) = (
                            m.exact(false, U256::from(x), 0).coeff * m.ten(gap),
                            m.exact(false, U256::from(y), 0).coeff,
                        );
                        let (neg, coeff) = match (minus, p >= q) {
                            (false, _) => (false, p + q),
                            (true, true) => (p == q && r == Rounding::Floor, p - q),
                            (true, false) => (true, q - p),
                        };
                        let exact = super::Exact {
                            neg,
                            coeff,
                            exp: e,
                            tail: false,
                        };
                        let want = m.finish(exact, e, r);
                        if e + gap <= small.etop() {
                            assert_eq!(small.add(a, b, false, r), want, "{x} {y} {gap} {e} {r:?}");
                            assert_eq!(small.add(b, a, false, r), want, "{x} {y} {gap} {e} {r:?}");
                        }
                    }
                }
            }
        }
    }
}
