//! Run with DEC_TEST_DIR pointing at the extracted GDA test archive.

use std::{collections::BTreeMap, env, fmt, fs, ops::Neg};

use decimal::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Bits96, Bits256, Context, Decimal, DecimalDivRem,
    DecimalExpRound, DecimalInterchange, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, InterchangeContext,
    MAX_PRECISION, Rounding, Status,
};

fn operand(v: &str) -> Option<Decimal> {
    if let Some((width, s)) = v.split_once('#').filter(|(a, _)| !a.is_empty()) {
        return Some(match width {
            "32" => s.parse::<Bid32>().ok()?.into(),
            "64" => s.parse::<Bid64>().ok()?.into(),
            "128" => s.parse::<Bid128>().ok()?.into(),
            _ => return None,
        });
    }
    if let Some(hex) = v.strip_prefix('#') {
        return Some(match hex.len() {
            8 => Bid32::from_dpd_bits(u32::from_str_radix(hex, 16).ok()?).into(),
            16 => Bid64::from_dpd_bits(u64::from_str_radix(hex, 16).ok()?).into(),
            32 => Bid128::from_dpd_bits(u128::from_str_radix(hex, 16).ok()?).into(),
            _ => return None,
        });
    }
    v.parse().ok()
}

/// The published archives exercise decNumber's implementation limits.
/// Apply them at the test boundary, independently of the expected answer.
/// Generated vectors exercise the ordinary library context directly.
struct TestContext {
    inner: Context,
    // Only pinned suites have a decNumber precision directive. It can
    // exceed the public limit even when the answer has very few digits.
    decnumber_precision: Option<usize>,
    rejected: bool,
}

impl TestContext {
    const DECNUMBER_MAX_PRECISION: usize = 999_999_999;

    fn math_limit(&self, op: &str, x: &Decimal, y: &Decimal, ext: bool) -> Option<Status> {
        let p = self.decnumber_precision?;
        let c = &self.inner;
        let invalid = Status::INVALID_CONTEXT | Status::INVALID_OPERATION;
        match op {
            // The subset checks its eight-digit precision limit before ln(0).
            "ln" | "log10" if !ext && p > 99_999_999 => return Some(invalid),
            "ln" | "log10" if !ext && x.is_zero() => return None,
            "power" if x.is_nan() || y.is_nan() || y.is_zero() => return None,
            "exp" | "ln" | "log10" | "power" => {}
            _ => return None,
        }

        // Subset operands round before the operation. Preserve input flags
        // on rejection. Accepted operations round their own original inputs.
        let mut input = Context::new(c.precision())
            .unwrap()
            .with_rounding(c.rounding);
        let (a, b);
        let (x, y) = if ext {
            (x, y)
        } else {
            a = input.round(x);
            b = input.round(y);
            if input.status().contains(Status::INEXACT) {
                input.raise(Status::LOST_DIGITS);
            }
            if matches!(op, "ln" | "log10") && x.adjusted() <= 999_999 && a.adjusted() > 999_999 {
                return Some(input.status() | Status::OVERFLOW);
            }
            (&a, &b)
        };
        let flags = input.status();

        // decGetInt reserves different sentinels at the two ends of its
        // range. Only powers outside this integer path use the math limits.
        if op == "power"
            && let Ok(n) = i64::try_from(y)
            && (-1_999_999_997..=999_999_999).contains(&n)
        {
            if !ext
                && n != 0
                && p + n.unsigned_abs().ilog10() as usize + 2 > Self::DECNUMBER_MAX_PRECISION
            {
                return Some(flags | Status::OVERFLOW);
            }
            return None;
        }
        let (min, max) = c.exponents();
        if p > 999_999 || min < -999_999 || max > 999_999 {
            return Some(flags | invalid);
        }
        if [x, y].iter().any(|v| {
            v.is_finite() && !v.is_zero() && !(-1_999_997..=999_999).contains(&v.adjusted())
        }) {
            return Some(flags | Status::INVALID_OPERATION);
        }
        None
    }

    /// Only reduce the working precision when we can prove that the result
    /// and conditions are unchanged. Fail on new unsupported archive cases.
    fn fit_precision(&mut self, declared: usize, op: &str, x: &Decimal, y: &Decimal, ext: bool) {
        let work = self.inner.precision();
        let (emin, emax) = self.inner.exponents();
        match (ext, op) {
            (true, "multiply") => {
                let exp = x.exponent() + y.exponent();
                let digits = x.precision() + y.precision();
                assert!(x.is_finite() && y.is_finite() && !x.is_zero() && !y.is_zero());
                assert!(digits < work && exp + digits as i64 <= emax + 1);
                // The coefficient fits. Only Etiny can force a cut. If
                // the working Etiny would cut too much, lower it to the
                // larger of the declared Etiny and the product exponent.
                // Fewer than work digits keeps that product subnormal.
                if exp < self.inner.etiny() {
                    let etiny = emin - declared as i64 + 1;
                    let min = exp.max(etiny) + work as i64 - 1;
                    self.inner = self.inner.with_exponents(min, emax).unwrap();
                }
            }
            (false, "ln" | "log10") => assert!(x.is_zero()),
            (false, "add" | "power") => {
                // Exact integer results with no input rounding or overflow.
                assert!(x.is_finite() && y.is_finite() && x.exponent() == 0 && y.exponent() == 0);
                let digits = if op == "add" {
                    x.precision().max(y.precision()) + 1
                } else {
                    let n = u32::try_from(y).unwrap();
                    assert!(n > 0);
                    x.precision().checked_mul(n as usize).unwrap()
                };
                assert!(digits <= work && digits as i64 <= emax + 1);
            }
            _ => panic!("unsupported archive precision {declared} for {op}"),
        }
    }
}

fn run(cx: &mut TestContext, op: &str, args: &[&str], want: &str, ext: bool) -> Option<String> {
    let c = &mut cx.inner;
    if op == "tosci" || op == "toeng" {
        let x = if ext {
            c.parse(args[0])
        } else {
            c.parse_simplified(args[0])
        };
        return Some(if op == "tosci" {
            x.to_string()
        } else {
            x.to_engineering_string()
        });
    }
    let mut operands = [Decimal::ZERO, Decimal::ZERO, Decimal::ZERO];
    assert!((1..=3).contains(&args.len()));
    for (slot, &token) in operands.iter_mut().zip(args) {
        let parsed = if token == "#" || (!ext && token == "?") {
            None
        } else {
            Some(operand(token)?)
        };
        if let Err(nan) = c.require_operand(parsed.as_ref()) {
            return Some(nan.to_string());
        }
        *slot = parsed?;
    }
    if let Some(declared) = cx.decnumber_precision {
        if declared > MAX_PRECISION {
            assert!(operands.iter().all(|v| v.precision() <= MAX_PRECISION));
        }
        // A subset quantum outside decNumber's input range reads as zero.
        if !ext && op == "quantize" && operands[1].adjusted() < -999_999_999 {
            operands[1] = Decimal::ZERO;
        }
        if let Some(flags) = cx.math_limit(op, &operands[0], &operands[1], ext) {
            cx.rejected = true;
            cx.inner.raise(flags);
            return Some(Decimal::NAN.to_string());
        }
        if declared > MAX_PRECISION {
            cx.fit_precision(declared, op, &operands[0], &operands[1], ext);
        }
    }
    let c = &mut cx.inner;
    let [x, y, third] = &operands;
    if !ext {
        use decimal::Simplified;
        let operation = match op {
            "add" => Simplified::Add(x, y),
            "subtract" => Simplified::Sub(x, y),
            "multiply" => Simplified::Mul(x, y),
            "divide" => Simplified::Div(x, y),
            "abs" => Simplified::Abs(x),
            "plus" => Simplified::Plus(x),
            "minus" => Simplified::Minus(x),
            "divideint" => Simplified::DivInt(x, y),
            "remainder" => Simplified::Rem(x, y),
            "remaindernear" => Simplified::RemNear(x, y),
            "power" => Simplified::Pow(x, y),
            "exp" => Simplified::Exp(x),
            "ln" => Simplified::Ln(x),
            "log10" => Simplified::Log10(x),
            "squareroot" => Simplified::Sqrt(x),
            "max" => Simplified::Max(x, y),
            "min" => Simplified::Min(x, y),
            "compare" => Simplified::Compare(x, y),
            "comparetotal" => Simplified::CompareTotal(x, y),
            "quantize" => Simplified::Quantize(x, y),
            "rescale" => Simplified::Rescale(x, y),
            "tointegral" => Simplified::Integral(x),
            "reduce" => Simplified::Reduce(x),
            "trim" => Simplified::Trim(x),
            "samequantum" => Simplified::SameQuantum(x, y),
            "fma" => Simplified::Fma(x, y, third),
            _ => return None,
        };
        return Some(c.simplified(operation).to_string());
    }
    if matches!(op, "copy" | "copyabs" | "copynegate" | "copysign")
        && args[0].starts_with('#')
        && want.starts_with('#')
    {
        macro_rules! copy {
            ($t:ty) => {{
                let bits = decimal::Dpd(<$t>::from_str_radix(&args[0][1..], 16).unwrap());
                let raw = match op {
                    "copyabs" => bits.with_sign(false),
                    "copynegate" => -bits,
                    "copysign" => bits.with_sign(y.is_sign_negative()),
                    _ => bits,
                };
                format!("#{:0width$X}", raw.0, width = <$t>::BITS as usize / 4)
            }};
        }
        return Some(match args[0].len() {
            9 => copy!(u32),
            17 => copy!(u64),
            33 => copy!(u128),
            _ => return None,
        });
    }
    let z = match op {
        "ln" => c.ln(x),
        "log10" => c.log10(x),
        "exp" => c.exp(x),
        "power" => c.pow(x, y),
        "trim" => x.trim(),
        "rescale" => c.rescale(x, y),
        "copy" | "canonical" => x.clone(),
        "copyabs" => x.abs(),
        "copynegate" => -x,
        "copysign" => x.copy_sign(y),
        "apply" if x.is_nan() => x.clone(),
        "apply" => c.round(x),
        "abs" => c.abs(x),
        "minus" => c.minus(x),
        "plus" => c.plus(x),
        "add" => c.add(x, y),
        "subtract" => c.sub(x, y),
        "multiply" => c.mul(x, y),
        "divide" => c.div(x, y),
        "divideint" => c.div_int(x, y),
        "remainder" => c.rem(x, y),
        "remaindernear" => c.rem_near(x, y),
        "fma" => c.fma(x, y, third),
        "squareroot" => c.sqrt(x),
        "quantize" => c.quantize_like(x, y),
        "reduce" => c.reduce(x),
        "tointegral" => c.integral_value(x),
        "tointegralx" => c.round_to_int(x),
        "class" => return Some(c.class(x).into()),
        // Each abstract value has one representation as a Decimal.
        "iscanonical" => Decimal::ONE,
        "isfinite" => u8::from(x.is_finite()).into(),
        "isinfinite" => u8::from(x.is_infinite()).into(),
        "isnan" => u8::from(x.is_nan()).into(),
        "isnormal" => u8::from(c.is_normal(x)).into(),
        "isqnan" => u8::from(x.is_nan() && !x.is_signaling()).into(),
        "issigned" => u8::from(x.is_sign_negative()).into(),
        "issnan" => u8::from(x.is_signaling()).into(),
        "issubnormal" => u8::from(c.is_subnormal(x)).into(),
        "iszero" => u8::from(x.is_zero()).into(),
        "samequantum" => Decimal::from(u8::from(x.same_quantum(y))),
        "nextplus" => c.next_plus(x),
        "nextminus" => c.next_minus(x),
        "nexttoward" => c.next_toward(x, y),
        "compare" => c.compare(x, y),
        "comparesig" => c.compare_signal(x, y),
        "comparetotal" => Decimal::from(x.total_cmp(y) as i8),
        "comparetotmag" => Decimal::from(x.total_cmp_abs(y) as i8),
        "max" => c.max(x, y),
        "min" => c.min(x, y),
        "maxmag" => c.max_mag(x, y),
        "minmag" => c.min_mag(x, y),
        "and" => c.and(x, y),
        "or" => c.or(x, y),
        "xor" => c.xor(x, y),
        "invert" => c.invert(x),
        "logb" => c.logb(x),
        "scaleb" => c.scaleb(x, y),
        "shift" => c.shift(x, y),
        "rotate" => c.rotate(x, y),
        _ => return None,
    };
    if let Some((w, _)) = want.split_once('#').filter(|(a, _)| !a.is_empty()) {
        let mut dest = match w {
            "64" => Context::DECIMAL64,
            "128" => Context::DECIMAL128,
            _ => return None,
        };
        dest.rounding = c.rounding;
        let value = dest.round(&z);
        c.raise(dest.status());
        return Some(format!("{w}#{value}"));
    }
    if want.starts_with('#') {
        // Round-to-integral preserves integral inputs. The interchange
        // conversion itself can still clamp the exponent.
        let z = if matches!(op, "tointegral" | "tointegralx") {
            c.round(&z)
        } else {
            z
        };
        return Some(match want.len() {
            9 => format!("#{:08X}", Bid32::round_from(&z, c.rounding).0.to_dpd_bits()),
            17 => format!(
                "#{:016X}",
                Bid64::round_from(&z, c.rounding).0.to_dpd_bits()
            ),
            33 => format!(
                "#{:032X}",
                Bid128::round_from(&z, c.rounding).0.to_dpd_bits()
            ),
            _ => return None,
        });
    }
    Some(z.to_string())
}

fn fields(line: &str) -> Vec<&str> {
    let mut s = line.trim();
    let mut v = vec![];
    while !s.is_empty() && !s.starts_with("--") {
        if let Some(q) = s.chars().next().filter(|q| matches!(q, '\'' | '"')) {
            s = &s[1..];
            let i = s.find(q).unwrap_or(s.len());
            v.push(&s[..i]);
            s = s.get(i + 1..).unwrap_or("").trim_start()
        } else {
            let i = s.find(char::is_whitespace).unwrap_or(s.len());
            v.push(&s[..i]);
            s = s[i..].trim_start()
        }
    }
    v
}

/// One vector with the directives in effect on its line.
struct Case<'a> {
    line: &'a str,
    id: &'a str,
    op: String,
    args: &'a [&'a str],
    want: &'a str,
    flags: Status,
    precision: usize,
    exponents: (i64, i64),
    rounding: Rounding,
    clamp: bool,
    extended: bool,
}

impl Case<'_> {
    fn context(&self, decnumber: bool) -> Result<TestContext, decimal::InvalidContext> {
        let work = if decnumber && self.precision > MAX_PRECISION {
            assert!(self.precision <= TestContext::DECNUMBER_MAX_PRECISION);
            assert!(!self.clamp && !matches!(self.op.as_str(), "tosci" | "toeng"));
            MAX_PRECISION
        } else {
            self.precision
        };
        let inner = Context::new(work)?
            .with_exponents(self.exponents.0, self.exponents.1)?
            .with_rounding(self.rounding)
            .with_clamp(self.clamp);
        Ok(TestContext {
            inner,
            decnumber_precision: decnumber.then_some(self.precision),
            rejected: false,
        })
    }
}

#[test]
fn archive_precision_preserves_power_limits() {
    let mut case = Case {
        line: "",
        id: "",
        op: "power".into(),
        args: &["2", "12"],
        want: "",
        flags: Status::EMPTY,
        precision: TestContext::DECNUMBER_MAX_PRECISION - 3,
        exponents: (-999_999, 999_999),
        rounding: Rounding::HalfUp,
        clamp: false,
        extended: false,
    };
    assert!(case.context(false).is_err());
    // Both contexts have the same working precision. Only the declared
    // precision determines whether the three extra power digits fit.
    for (want, flags) in [("4096", Status::EMPTY), ("NaN", Status::OVERFLOW)] {
        let mut cx = case.context(true).unwrap();
        assert_eq!(cx.inner.precision(), MAX_PRECISION);
        assert_eq!(
            run(&mut cx, &case.op, case.args, "", false).as_deref(),
            Some(want)
        );
        assert_eq!(cx.inner.status(), flags);
        case.precision += 1;
    }
}

#[test]
fn archive_precision_preserves_subnormal_products() {
    let p = TestContext::DECNUMBER_MAX_PRECISION;
    let etiny = -99 - p as i64 + 1;
    let tiny = Status::SUBNORMAL;
    let zero = tiny | Status::UNDERFLOW | Status::CLAMPED | Status::INEXACT | Status::ROUNDED;
    for (exp, want, flags) in [
        (-100, "1E-100".to_owned(), tiny),
        (etiny, format!("1E{etiny}"), tiny),
        (etiny - 1, format!("0E{etiny}"), zero),
    ] {
        let mut cx = TestContext {
            inner: Context::new(MAX_PRECISION)
                .unwrap()
                .with_exponents(-99, 99)
                .unwrap(),
            decnumber_precision: Some(p),
            rejected: false,
        };
        let got = run(&mut cx, "multiply", &["1", &format!("1e{exp}")], "", true);
        assert_eq!(got, Some(want));
        assert_eq!(cx.inner.status(), flags);
    }
}

/// The aggregate signals required by the exceptional conditions section.
fn condition(name: &str) -> Status {
    match name.to_ascii_lowercase().as_str() {
        "invalid_context" => Status::INVALID_CONTEXT | Status::INVALID_OPERATION,
        "clamped" => Status::CLAMPED,
        "conversion_syntax" => Status::CONVERSION_SYNTAX | Status::INVALID_OPERATION,
        "division_by_zero" => Status::DIVISION_BY_ZERO,
        "division_impossible" => Status::DIVISION_IMPOSSIBLE | Status::INVALID_OPERATION,
        "division_undefined" => Status::DIVISION_UNDEFINED | Status::INVALID_OPERATION,
        "inexact" => Status::INEXACT,
        "lost_digits" => Status::LOST_DIGITS,
        "invalid_operation" => Status::INVALID_OPERATION,
        "overflow" => Status::OVERFLOW,
        "rounded" => Status::ROUNDED,
        "subnormal" => Status::SUBNORMAL,
        "underflow" => Status::UNDERFLOW,
        _ => panic!("unknown condition {name}"),
    }
}

/// Visit every vector below DEC_TEST_DIR and return the number of files.
fn visit(mut f: impl FnMut(&Case<'_>)) -> usize {
    let mut files = fs::read_dir(env::var("DEC_TEST_DIR").unwrap())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".decTest"))
        .collect::<Vec<_>>();
    files.sort();
    for path in &files {
        let (mut p, mut min, mut max, mut r, mut clamp, mut ext) =
            (9, -999999999, 999999999, Rounding::HalfUp, false, true);
        for line in String::from_utf8_lossy(&fs::read(path).unwrap()).lines() {
            let v = fields(line);
            if v.len() < 2 {
                continue;
            }
            let arg = v[1].to_ascii_lowercase();
            if v[0].ends_with(':') {
                match v[0].to_ascii_lowercase().as_str() {
                    "precision:" => p = arg.parse().unwrap(),
                    "maxexponent:" => max = arg.parse().unwrap(),
                    "minexponent:" => min = arg.parse().unwrap(),
                    "extended:" => ext = arg == "1",
                    "clamp:" => clamp = arg == "1",
                    "rounding:" => {
                        r = match arg.as_str() {
                            "half_up" => Rounding::HalfUp,
                            "half_even" => Rounding::HalfEven,
                            "half_down" => Rounding::HalfDown,
                            "up" => Rounding::Up,
                            "down" => Rounding::Down,
                            "floor" => Rounding::Floor,
                            "ceiling" => Rounding::Ceiling,
                            "05up" => Rounding::ZeroFiveUp,
                            _ => panic!("{arg}"),
                        }
                    }
                    _ => {}
                }
                continue;
            }
            let Some(i) = v.iter().position(|s| *s == "->") else {
                continue;
            };
            f(&Case {
                line,
                id: v[0],
                // CPython's additional vectors spell two names differently.
                op: match arg.as_str() {
                    "max_mag" => "maxmag".into(),
                    "min_mag" => "minmag".into(),
                    _ => arg,
                },
                args: &v[2..i],
                want: v[i + 1],
                flags: v[i + 2..]
                    .iter()
                    .fold(Status::EMPTY, |a, s| a | condition(s)),
                precision: p,
                exponents: (min, max),
                rounding: r,
                clamp,
                extended: ext,
            });
        }
    }
    files.len()
}

/// Count failures by operation and print the first few of each.
#[derive(Default)]
struct Failures(BTreeMap<String, usize>);

impl Failures {
    fn add(&mut self, case: &Case<'_>, kind: &str, got: &str, flags: Status) {
        let n = self.0.entry(format!("{kind}{}", case.op)).or_insert(0);
        *n += 1;
        if *n <= 10 || env::var_os("VERBOSE").is_some() {
            eprintln!(
                "{} | {kind}{got} {flags:?} [p={}, {:?}]",
                case.line, case.precision, case.rounding
            )
        }
    }
}

#[test]
#[ignore = "requires the external GDA archive"]
fn dectest() {
    let decnumber =
        env::var_os("PINNED_DEC_TEST").is_some() || env::var_os("PINNED_SUBSET").is_some();
    let mut oversized = 0;
    let mut rejected = 0;
    let mut tested = 0;
    let mut conditions_only = 0;
    let mut errata = 0;
    let mut failed = Failures::default();
    let file_count = visit(|case| {
        let expected = case.want;
        let normalized = if expected.contains('#') && !expected.starts_with('#') {
            operand(expected).map(|d| format!("{}#{d}", expected.split_once('#').unwrap().0))
        } else {
            None
        };
        let want = normalized.as_deref().unwrap_or(expected);
        assert!(
            !case.extended || want != "?",
            "unsupported vector: {}",
            case.line
        );
        let mut c = case
            .context(decnumber)
            .unwrap_or_else(|e| panic!("{} at precision {}: {e}", case.id, case.precision));
        let Some(got) = run(&mut c, &case.op, case.args, want, case.extended) else {
            panic!("unhandled case: {}", case.line);
        };
        oversized += usize::from(case.precision > MAX_PRECISION);
        rejected += usize::from(c.rejected);
        let c = c.inner;
        tested += 1;
        conditions_only += usize::from(want == "?");
        // The two archives disagree. Only accept the corrected reference
        // on the hash-pinned subset suite, after checking the full input.
        let want = if env::var_os("PINNED_SUBSET").is_some()
            && !case.extended
            && case.id == "ln116"
            && case.op == "ln"
            && case.precision == 17
            && case.args == ["0.99999991000000405"]
            && want == "-8.9999999999999879E-8"
        {
            errata += 1;
            eprintln!("ln116: subset reference {want}, extended lnx116 -8.9999999999999878E-8");
            "-8.9999999999999878E-8"
        } else {
            want
        };
        if !(want == "?" || got == want || want.starts_with('#') && got.eq_ignore_ascii_case(want))
            || case.flags != c.status()
        {
            failed.add(case, "", &got, c.status());
        }
    });
    let failed = failed.0;
    eprintln!(
        "Ran {tested} in {file_count} files ({conditions_only} flags only, {errata} errata, {rejected} decNumber rejections, {oversized} above MAX_PRECISION), failed {failed:?}"
    );
    if env::var_os("PINNED_DEC_TEST").is_some() {
        assert_eq!(file_count, 144);
        assert_eq!(tested, 65127);
        assert_eq!((rejected, oversized), (22, 15));
    }
    if env::var_os("PINNED_SUBSET").is_some() {
        assert_eq!(
            (file_count, tested, conditions_only, errata),
            (32, 16164, 1361, 1)
        );
        assert_eq!((rejected, oversized), (11, 10));
    }
    assert!(tested > 0);
    assert!(failed.is_empty());
}

/// Text of the result and the conditions the kernel raised.
type Native = (String, Status);

/// Hexadecimal words in the vectors exist for three widths.
trait Word: Sized {
    fn read(s: &str) -> Option<Self>;
    fn write(self) -> String;
}
macro_rules! word {
    ($($t:ty),*) => {$(
        impl Word for $t {
            fn read(s: &str) -> Option<Self> {
                let s = s.strip_prefix('#')?;
                (s.len() == Self::BITS as usize / 4)
                    .then(|| Self::from_str_radix(s, 16).unwrap())
            }
            fn write(self) -> String {
                format!("#{self:0width$X}", width = Self::BITS as usize / 4)
            }
        }
    )*};
}
word!(u32, u64, u128);
macro_rules! no_word {
    ($($t:ty),*) => {$(
        impl Word for $t {
            fn read(_: &str) -> Option<Self> {
                None
            }
            fn write(self) -> String {
                unreachable!("no published words")
            }
        }
    )*};
}
no_word!(Bits96, Bits256);

/// Execute a vector in one interchange type, without a Context. None means
/// the type cannot hold an operand exactly or IEEE 754 defines the
/// operation differently.
fn native<T>(case: &Case<'_>) -> Option<Native>
where
    T: DecimalInterchange + DecimalDivRem + DecimalExpRound + fmt::Display,
    T: Neg<Output = T>,
    T::Bits: Word,
{
    let op = case.op.as_str();
    // Redundant declets survive only in the DPD types.
    let dpd = T::ONE.to_bits() == T::ONE.to_dpd_bits();
    let mut cx = InterchangeContext::new(case.rounding);
    let show = |x: T| {
        if case.want.starts_with('#') {
            if dpd { x.to_bits() } else { x.to_dpd_bits() }.write()
        } else {
            x.to_string()
        }
    };
    // Clamped formats fold large exponents down. Unclamped vectors only
    // apply when every value already has the exponent it needs.
    if !case.clamp
        && !case.want.starts_with('#')
        && case.want.parse::<Decimal>().is_ok()
        && T::parse_quantum(case.want).is_err()
    {
        return None;
    }
    if op == "tosci" || op == "apply" && !case.args[0].contains('#') {
        let z = cx.parse::<T>(case.args[0]);
        return Some((show(z), cx.status()));
    }
    let mut v = [T::ZERO; 3];
    for (slot, s) in v.iter_mut().zip(case.args) {
        *slot = match T::Bits::read(s) {
            // Retain redundant declets where the storage can hold them.
            Some(w) if dpd => T::from_bits(w),
            Some(w) => T::from_dpd_bits(w),
            None => T::parse_quantum(s).ok()?,
        };
    }
    let [x, y, z] = v;
    // Copying a redundant DPD word cannot be observed through BID.
    if !dpd
        && op.starts_with("copy")
        && T::Bits::read(case.want).is_some_and(|w| T::from_dpd_bits(w).to_dpd_bits() != w)
    {
        return None;
    }
    let value = match op {
        "add" => cx.add(x, y),
        "subtract" => cx.sub(x, y),
        "multiply" => cx.mul(x, y),
        "divide" => cx.div(x, y),
        "divideint" => cx.div_int(x, y),
        "remainder" => cx.rem(x, y),
        "remaindernear" => cx.rem_near(x, y),
        "fma" => cx.fma(x, y, z),
        "abs" => cx.abs(x),
        "plus" => cx.plus(x),
        "minus" => cx.minus(x),
        "reduce" => cx.reduce(x),
        // The specification fixes the rounding mode of these four. IEEE
        // 754 raises division by zero for the logarithm of zero.
        "squareroot" => cx.record(x.sqrt_round(Rounding::HalfEven)),
        "exp" => cx.record(x.exp_round(Rounding::HalfEven)),
        "ln" | "log10" if x.is_zero() => return None,
        "ln" => cx.record(x.ln_round(Rounding::HalfEven)),
        "log10" => cx.record(x.log10_round(Rounding::HalfEven)),
        "quantize" => cx.quantize_like(x, y),
        "tointegral" => cx.integral_value(x),
        "tointegralx" => cx.round_to_int(x),
        "scaleb" => cx.scaleb_like(x, y),
        "logb" => cx.logb(x),
        "shift" => cx.shift(x, y),
        "rotate" => cx.rotate(x, y),
        "and" => cx.and(x, y),
        "or" => cx.or(x, y),
        "xor" => cx.xor(x, y),
        "invert" => cx.invert(x),
        "nextplus" => cx.next_plus(x),
        "nextminus" => cx.next_minus(x),
        "nexttoward" => cx.next_toward(x, y),
        "max" => cx.max(x, y),
        "min" => cx.min(x, y),
        "maxmag" => cx.max_mag(x, y),
        "minmag" => cx.min_mag(x, y),
        "compare" => cx.compare(x, y),
        "comparesig" => cx.compare_signal(x, y),
        "canonical" => x.canonical(),
        "copy" => x,
        "copyabs" => x.try_abs().unwrap(),
        "copynegate" => -x,
        "copysign" => x.try_copy_sign(&y).unwrap(),
        "comparetotal" => return Some(((x.total_cmp(&y) as i8).to_string(), cx.status())),
        "comparetotmag" => return Some(((x.total_cmp_abs(&y) as i8).to_string(), cx.status())),
        "class" => return Some((x.class().into(), cx.status())),
        _ => {
            let bit = match op {
                "samequantum" => x.same_quantum(&y),
                "iscanonical" => x.is_canonical(),
                "isfinite" => x.is_finite(),
                "isinfinite" => x.is_infinite(),
                "isnan" => x.is_nan(),
                "isnormal" => x.is_normal(),
                "isqnan" => x.is_nan() && !x.is_signaling(),
                "issigned" => x.is_sign_negative(),
                "issnan" => x.is_signaling(),
                "issubnormal" => x.is_subnormal(),
                "iszero" => x.is_zero(),
                // Context::pow and Decimal::to_engineering_string cover these.
                "power" | "toeng" | "apply" => return None,
                _ => panic!("unhandled case: {}", case.line),
            };
            return Some((u8::from(bit).to_string(), cx.status()));
        }
    };
    Some((show(value), cx.status()))
}

/// Run the published vectors directly on the BID and DPD kernels.
#[test]
#[ignore = "requires the external GDA archive"]
fn native_words() {
    let mut failed = Failures::default();
    let mut ran = BTreeMap::<String, usize>::new();
    let mut skipped = BTreeMap::<String, usize>::new();
    visit(|case| {
        type Run = fn(&Case<'_>) -> Option<Native>;
        let formats: [(&str, Run); 2] = match (case.precision, case.exponents) {
            (7, (-95, 96)) => [("Bid32 ", native::<Bid32>), ("Dpd32 ", native::<Dpd32>)],
            (16, (-383, 384)) => [("Bid64 ", native::<Bid64>), ("Dpd64 ", native::<Dpd64>)],
            (25, (-1535, 1536)) => [("Bid96 ", native::<Bid96>), ("Dpd96 ", native::<Dpd96>)],
            (34, (-6143, 6144)) => [("Bid128 ", native::<Bid128>), ("Dpd128 ", native::<Dpd128>)],
            (70, (-1572863, 1572864)) => {
                [("Bid256 ", native::<Bid256>), ("Dpd256 ", native::<Dpd256>)]
            }
            _ => return,
        };
        if !case.extended {
            return;
        }
        for (name, f) in formats {
            let Some((got, flags)) = f(case) else {
                *skipped.entry(case.op.clone()).or_default() += 1;
                continue;
            };
            *ran.entry(case.op.clone()).or_default() += 1;
            let want = if case.want.starts_with('#') {
                &case.want.to_ascii_uppercase()
            } else {
                case.want
            };
            if got != want || flags != case.flags {
                failed.add(case, name, &got, flags);
            }
        }
    });
    let total = ran.values().sum::<usize>();
    eprintln!("Ran {total} native cases: {ran:?}");
    eprintln!("Not representable or defined by IEEE 754: {skipped:?}");
    eprintln!("Failed {:?}", failed.0);
    assert!(total > 0);
    assert!(failed.0.is_empty());
}
