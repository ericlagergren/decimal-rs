//! Run with DEC_TEST_DIR pointing at the extracted GDA test archive.
#![cfg(test)]

use std::{collections::BTreeMap, env, fmt, fs, ops::Neg};

use numkit::{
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
        use numkit::Simplified;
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
                let bits = numkit::Dpd(<$t>::from_str_radix(&args[0][1..], 16).unwrap());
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
    deliver(c, z, op, want)
}

/// Write a result in the notation of the expected one.
fn deliver(c: &mut Context, z: Decimal, op: &str, want: &str) -> Option<String> {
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
    fn context(&self, decnumber: bool) -> Result<TestContext, numkit::InvalidContext> {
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

/// Everything the vectors need from an interchange type. Two methods are
/// inherent, so that generic code has to name them.
trait Format:
    DecimalInterchange + DecimalDivRem + DecimalExpRound + fmt::Display + Neg<Output = Self>
{
    fn power(self, y: Self, mode: Rounding) -> (Self, Status);
    fn engineer(self) -> String;
    fn exact(self) -> Decimal;
}
macro_rules! format_type {
    ($($t:ty),*) => {$(
        impl Format for $t {
            fn power(self, y: Self, mode: Rounding) -> (Self, Status) {
                self.pow_round(y, mode)
            }
            fn engineer(self) -> String {
                self.engineering().to_string()
            }
            fn exact(self) -> Decimal {
                self.into()
            }
        }
    )*};
}
format_type!(
    Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256
);

/// Raise the one condition where IEEE 754 differs from the specification,
/// after checking that the kernel did.
fn logarithm<T: Format>(x: T, f: fn(T, Rounding) -> (T, Status), mode: Rounding) -> (T, Status) {
    let (z, flags) = f(x, mode);
    if x.is_zero() {
        assert_eq!(flags, Status::DIVISION_BY_ZERO);
        return (z, Status::EMPTY);
    }
    (z, flags)
}

/// Execute a vector whose limits are those of the type, without a Context.
/// None means that the type cannot hold an operand or the unclamped result.
/// [`widened`] takes those.
fn native<T: Format>(case: &Case<'_>) -> Option<Native>
where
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
    if matches!(op, "tosci" | "toeng") || op == "apply" && !case.args[0].contains('#') {
        let z = cx.parse::<T>(case.args[0]);
        if !case.clamp && cx.status().contains(Status::CLAMPED) && z.exponent() > 0 {
            return None;
        }
        let text = if op == "toeng" { z.engineer() } else { show(z) };
        return Some((text, cx.status()));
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
        "ln" => cx.record(logarithm(x, T::ln_round, Rounding::HalfEven)),
        "log10" => cx.record(logarithm(x, T::log10_round, Rounding::HalfEven)),
        "power" => cx.record(x.power(y, case.rounding)),
        // Only a word gets here, which the text reproduces.
        "apply" => cx.parse(&x.to_string()),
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
                _ => panic!("unhandled case: {}", case.line),
            };
            return Some((u8::from(bit).to_string(), cx.status()));
        }
    };
    Some((show(value), cx.status()))
}

/// Reason why a type cannot take part in a vector.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Missing {
    /// The type is too narrow for an operand, the result or its rounding.
    Narrow,
    /// A mathematical function that the limits of the context forbid.
    Forbidden,
    /// An absent operand, which no word represents.
    Absent,
}

/// Decimal exponents change without touching the digits.
trait Shifted {
    fn shifted(&self, n: i64) -> Self;
}
impl Shifted for Decimal {
    fn shifted(&self, n: i64) -> Self {
        if n == 0 || !self.is_finite() {
            return self.clone();
        }
        let sign = if self.is_sign_negative() { "-" } else { "" };
        let text = format!("{sign}{}E{}", self.coefficient(), n - self.scale());
        text.parse().expect("exponents of the vectors are in range")
    }
}

/// Bring the exponents of the operands near zero where this only moves the
/// exponent of the result, which is returned.
fn homogeneous(op: &str, args: &mut [Decimal]) -> Option<i64> {
    let exp = |x: &Decimal| if x.is_finite() { -x.scale() } else { 0 };
    match op {
        "multiply" | "divide" => {
            let moved = [exp(&args[0]), exp(&args[1])];
            for (x, n) in args.iter_mut().zip(moved) {
                *x = x.shifted(-n);
            }
            Some(moved[0] + if op == "divide" { -moved[1] } else { moved[1] })
        }
        "add" | "subtract" | "compare" | "comparesig" | "comparetotal" | "comparetotmag"
        | "max" | "min" | "maxmag" | "minmag" | "divideint" | "remainder" | "remaindernear"
        | "quantize" | "rescale" | "plus" | "minus" | "abs" | "samequantum" => {
            let mut finite = args
                .iter()
                .filter(|x| x.is_finite())
                .map(exp)
                .collect::<Vec<_>>();
            finite.sort();
            let middle = finite.first()?.midpoint(*finite.last()?);
            for x in args {
                *x = x.shifted(-middle);
            }
            Some(if op == "divideint" { 0 } else { middle })
        }
        _ => None,
    }
}

/// Execute a vector on a type with more digits than its context.
///
/// `ZeroFiveUp` leaves an inexact result with a last digit other than 0 and
/// 5, so that a second rounding to fewer digits cannot go wrong. The kernel
/// computes the result. The context only rounds it and applies the limits
/// that the specification derives from the precision and exponent bounds.
fn widened<T: Format>(case: &Case<'_>) -> Result<Native, Missing> {
    let op = case.op.as_str();
    let (p, (emin, emax)) = (case.precision, case.exponents);
    if case.args.contains(&"#") {
        return Err(Missing::Absent);
    }
    let mut limits = case.context(true).unwrap();
    let mut c = limits.inner;
    let range = Status::OVERFLOW | Status::UNDERFLOW | Status::CLAMPED | Status::SUBNORMAL;
    // The wide result is exact, or has a digit to spare. A result beyond the
    // wide range is also beyond a narrower one, and `ZeroFiveUp` turns it
    // into the largest or least number, which the context then rounds.
    let mut beyond = Status::EMPTY;
    if op != "scaleb" && T::EMAX > emax {
        beyond |= Status::OVERFLOW;
    }
    if op != "scaleb" && T::EMIN - (T::DIGITS as i64) < emin - p as i64 {
        beyond |= Status::UNDERFLOW | Status::SUBNORMAL;
    }
    let fits = |z: &T, flags: Status| {
        !flags.intersects(range & !beyond)
            && (!flags.intersects(range) || z.is_finite() && !z.is_zero())
            && (T::DIGITS > p || !flags.intersects(Status::INEXACT | Status::ROUNDED))
            && T::parse_quantum(&z.to_string()).is_ok()
    };
    let nan = |detail: Status| ("NaN".to_string(), detail | Status::INVALID_OPERATION);

    if matches!(op, "tosci" | "toeng") {
        let (z, flags) = match T::parse_round(case.args[0], Rounding::ZeroFiveUp) {
            Ok(z) => z,
            Err(_) if case.args[0].parse::<Decimal>().is_ok() => return Err(Missing::Narrow),
            Err(_) => return Ok(nan(Status::CONVERSION_SYNTAX)),
        };
        if !fits(&z, flags) {
            return Err(Missing::Narrow);
        }
        // The payload of a NaN in a string has to fit the context.
        if z.is_nan() {
            let digits = case.args[0].trim_start_matches(|c: char| !c.is_ascii_digit());
            if digits.trim_start_matches('0').len() > p - usize::from(case.clamp) {
                return Ok(nan(Status::CONVERSION_SYNTAX));
            }
        }
        let z = if z.is_nan() {
            z.exact()
        } else {
            c.round(&z.exact())
        };
        let text = if op == "toeng" {
            z.to_engineering_string()
        } else {
            z.to_string()
        };
        return Ok((text, c.status() | flags & !range));
    }

    let mut args = case
        .args
        .iter()
        .map(|s| operand(s).unwrap())
        .collect::<Vec<_>>();
    // The other operations with such a precision are forbidden.
    if p > MAX_PRECISION && op == "multiply" {
        limits.fit_precision(p, op, &args[0], &args[1], true);
        c = limits.inner;
    }
    // Rescaling is quantizing to a power of ten.
    if op == "rescale" && args[1].is_finite() && !args[0].is_nan() {
        let Some(n) = args[1]
            .is_integer()
            .then(|| i64::try_from(&args[1]).ok())
            .flatten()
        else {
            return Ok(nan(Status::EMPTY));
        };
        // No type reaches this exponent, and sums of a few such exponents fit
        // an i64.
        if n.unsigned_abs() > 1 << 31 {
            return Err(Missing::Narrow);
        }
        args[1] = Decimal::new(1, 0).shifted(n);
    }
    // Move exponents that the type does not reach, and the result back.
    let mut offset = 0;
    if args
        .iter()
        .any(|x| T::parse_quantum(&x.to_string()).is_err())
    {
        offset = homogeneous(op, &mut args).ok_or(Missing::Narrow)?;
    }
    let mut v = [T::ZERO; 3];
    for (slot, x) in v.iter_mut().zip(&args) {
        *slot = T::parse_quantum(&x.to_string()).map_err(|_| Missing::Narrow)?;
    }
    let [x, y, third] = v;
    if matches!(op, "exp" | "ln" | "log10" | "power") {
        // The specification limits the precision and the exponents of these
        // functions to 999,999. The least subnormal number is lower by the
        // precision less one. decNumber exempts integer powers, but only
        // for exponents from -1,999,999,997 through 999,999,999.
        let whole =
            i64::try_from(&y.exact()).is_ok_and(|n| (-1_999_999_997..=999_999_999).contains(&n));
        let allowed = |z: T| {
            !z.is_finite() || z.is_zero() || (-1_999_997..=999_999).contains(&z.exact().adjusted())
        };
        let limits =
            p <= 999_999 && emax <= 999_999 && emin >= -999_999 && allowed(x) && allowed(y);
        if !limits && !(op == "power" && whole) && !x.is_nan() && !y.is_nan() {
            return Err(Missing::Forbidden);
        }
    }
    // These depend on every digit or exponent that the context allows.
    if matches!(
        op,
        "scaleb"
            | "and"
            | "or"
            | "xor"
            | "invert"
            | "shift"
            | "rotate"
            | "nextplus"
            | "nextminus"
            | "nexttoward"
            | "class"
    ) && (T::DIGITS < p || T::EMAX < emax || T::EMIN > emin)
    {
        return Err(Missing::Narrow);
    }

    // Run once with room for the second rounding, and again in the given
    // direction if the result is exact. It selects the sign of a zero.
    let odd = |f: &dyn Fn(&mut InterchangeContext) -> T| {
        let run = |mode| {
            let mut cx = InterchangeContext::new(mode);
            (f(&mut cx), cx.status())
        };
        let (z, flags) = run(Rounding::ZeroFiveUp);
        if flags.intersects(Status::INEXACT) {
            (z, flags)
        } else {
            run(case.rounding)
        }
    };
    // Operations that never round, or that round to an integer or a quantum.
    let mut cx = InterchangeContext::new(case.rounding);
    let digits = |z: T| z.exact().precision();
    let integer = |y: T| {
        let y = y.exact();
        (y.is_finite() && y.is_integer()).then(|| i64::try_from(&y).unwrap_or(i64::MAX))
    };
    // Keep the low p digits by pushing the others out of the word.
    let spare = (T::DIGITS - p.min(T::DIGITS)) as i64;
    let small = |n: i64| T::parse_quantum(&n.to_string()).unwrap();
    let mask = |cx: &mut InterchangeContext, z: T| {
        let z = cx.shift(z, small(spare));
        cx.shift(z, small(-spare))
    };

    let (z, flags) = match op {
        "add" => odd(&|cx| cx.add(x, y)),
        "subtract" => odd(&|cx| cx.sub(x, y)),
        "multiply" => odd(&|cx| cx.mul(x, y)),
        "divide" => odd(&|cx| cx.div(x, y)),
        "fma" => odd(&|cx| cx.fma(x, y, third)),
        "abs" => odd(&|cx| cx.abs(x)),
        "plus" => odd(&|cx| cx.plus(x)),
        "minus" => odd(&|cx| cx.minus(x)),
        "power" => odd(&|cx| cx.record(x.power(y, cx.rounding))),
        "squareroot" | "exp" | "ln" | "log10" => {
            // The specification fixes the rounding mode of these four.
            c.rounding = Rounding::HalfEven;
            match op {
                "squareroot" => x.sqrt_round(Rounding::ZeroFiveUp),
                "exp" => x.exp_round(Rounding::ZeroFiveUp),
                "ln" => logarithm(x, T::ln_round, Rounding::ZeroFiveUp),
                _ => logarithm(x, T::log10_round, Rounding::ZeroFiveUp),
            }
        }
        "max" => (cx.max(x, y), cx.status()),
        "min" => (cx.min(x, y), cx.status()),
        "maxmag" => (cx.max_mag(x, y), cx.status()),
        "minmag" => (cx.min_mag(x, y), cx.status()),
        "compare" => (cx.compare(x, y), cx.status()),
        "comparesig" => (cx.compare_signal(x, y), cx.status()),
        "logb" => (cx.logb(x), cx.status()),
        "divideint" | "remainder" | "remaindernear" => {
            let q = cx.div_int(x, y);
            if T::DIGITS < p && cx.status().contains(Status::DIVISION_IMPOSSIBLE) {
                return Err(Missing::Narrow);
            }
            // The nearest quotient of a long dividend can round up to 10^p.
            let up = op == "remaindernear"
                && q.is_finite()
                && q.exact().abs().to_string() == "9".repeat(p)
                && cx.rem_near(x, y).to_string() != cx.rem(x, y).to_string();
            if q.is_finite() && (digits(q) > p || up) {
                return Ok(nan(Status::DIVISION_IMPOSSIBLE));
            }
            if op != "divideint" {
                cx = InterchangeContext::new(case.rounding);
            }
            let z = match op {
                "divideint" => q,
                "remainder" => cx.rem(x, y),
                _ => cx.rem_near(x, y),
            };
            (z, cx.status())
        }
        "quantize" | "rescale" => {
            let z = cx.quantize_like(x, y);
            // The specification checks the requested exponent first.
            if x.is_finite() && y.is_finite() {
                let exp = offset - y.exact().scale();
                if z.is_nan() && T::DIGITS <= p {
                    return Err(Missing::Narrow);
                }
                if z.is_nan() || exp < emin + 1 - p as i64 {
                    return Ok(nan(Status::EMPTY));
                }
                let z = z.exact().shifted(offset);
                if z.precision() > p || z.adjusted() > emax || exp > emax {
                    return Ok(nan(Status::EMPTY));
                }
                let z = c.round(&z);
                let text = deliver(&mut c, z, op, case.want).unwrap();
                return Ok((text, c.status() | cx.status() & !range));
            }
            (z, cx.status())
        }
        "scaleb" => {
            let limit = 2 * (emax + p as i64);
            if !x.is_nan()
                && !y.is_nan()
                && !integer(y).is_some_and(|n| (-limit..=limit).contains(&n))
            {
                return Ok(nan(Status::EMPTY));
            }
            (cx.scaleb_like(x, y), cx.status())
        }
        "reduce" => {
            // Round before removing zeros, which reports nothing.
            let z = c.round(&x.exact());
            let flags = c.status()
                | if x.is_signaling() {
                    Status::INVALID_OPERATION
                } else {
                    Status::EMPTY
                };
            let z = T::parse_quantum(&z.to_string()).map_err(|_| Missing::Narrow)?;
            let z = cx.reduce(z).exact();
            if z.is_finite() && z.trim().scale() != z.scale() {
                // The type has no exponent for the short form.
                return Err(Missing::Narrow);
            }
            let z = c.round(&z);
            return Ok((deliver(&mut c, z, op, case.want).unwrap(), flags));
        }
        "and" | "or" | "xor" | "invert" => {
            let z = match op {
                "and" => cx.and(x, y),
                "or" => cx.or(x, y),
                "xor" => cx.xor(x, y),
                _ => cx.invert(x),
            };
            (if z.is_nan() { z } else { mask(&mut cx, z) }, cx.status())
        }
        "shift" | "rotate" => {
            if !x.is_nan()
                && !y.is_nan()
                && !integer(y).is_some_and(|n| n.unsigned_abs() <= p as u64)
            {
                return Ok(nan(Status::EMPTY));
            }
            let x = if x.is_finite() { mask(&mut cx, x) } else { x };
            let mut z = cx.shift(x, y);
            if x.is_finite() && !z.is_nan() {
                z = mask(&mut cx, z);
                if op == "rotate" {
                    // The two halves of the coefficient do not overlap.
                    let n = integer(y).unwrap();
                    let other = if n > 0 { n - p as i64 } else { n + p as i64 };
                    let rest = cx.shift(x, small(other));
                    let rest = mask(&mut cx, rest);
                    if n != 0 && !rest.is_zero() {
                        z = cx.add(z, rest);
                    }
                }
                let text = deliver(&mut c, z.exact(), op, case.want).unwrap();
                return Ok((text, c.status()));
            }
            (z, cx.status())
        }
        "nextplus" | "nextminus" | "nexttoward" => {
            // The next wide number, rounded in the same direction, is the
            // next number of the context.
            let up = match op {
                "nextplus" => true,
                "nextminus" => false,
                _ => cx.compare(x, y).exact().is_sign_negative(),
            };
            let z = match op {
                "nextplus" => cx.next_plus(x),
                "nextminus" => cx.next_minus(x),
                _ => cx.next_toward(x, y),
            };
            if z.is_nan() {
                (z, cx.status())
            } else if op == "nexttoward" && x.exact() == y.exact() {
                return Ok((x.try_copy_sign(&y).unwrap().to_string(), Status::EMPTY));
            } else {
                c.rounding = if up {
                    Rounding::Ceiling
                } else {
                    Rounding::Floor
                };
                let z = c.round(&z.exact());
                // nextToward signals a step beyond the normal range even
                // when the wider neighbor rounds to the result exactly.
                let mut flags = Status::EMPTY;
                if op == "nexttoward" {
                    if z.is_infinite() {
                        flags = Status::OVERFLOW | Status::INEXACT | Status::ROUNDED;
                    } else if z.is_zero() || c.is_subnormal(&z) {
                        flags = Status::UNDERFLOW
                            | Status::SUBNORMAL
                            | Status::INEXACT
                            | Status::ROUNDED;
                        if z.is_zero() {
                            flags |= Status::CLAMPED;
                        }
                    }
                }
                return Ok((z.to_string(), flags));
            }
        }
        // These do not round, whatever the precision.
        "tointegral" | "tointegralx" | "trim" | "canonical" | "copy" | "copyabs" | "copynegate"
        | "copysign" | "apply" => {
            let z = match op {
                "tointegral" => cx.integral_value(x),
                "tointegralx" => cx.round_to_int(x),
                "trim" if x.is_nan() => x,
                // Zeros of an integer stay.
                "trim" => {
                    let z = cx.reduce(x);
                    let whole = z.exact().scale() < 0 && x.exact().scale() >= 0;
                    if whole { cx.quantize(z, 0) } else { z }
                }
                "copyabs" => x.try_abs().unwrap(),
                "copynegate" => -x,
                "copysign" => x.try_copy_sign(&y).unwrap(),
                _ => x,
            };
            let mut z = z.exact();
            if op == "apply" && !z.is_nan() || op.starts_with("tointegral") && z.is_nan() {
                z = c.round(&z);
            }
            let text = deliver(&mut c, z, op, case.want).unwrap();
            return Ok((text, c.status() | cx.status() & !range));
        }
        "comparetotal" => return Ok(((x.total_cmp(&y) as i8).to_string(), Status::EMPTY)),
        "comparetotmag" => return Ok(((x.total_cmp_abs(&y) as i8).to_string(), Status::EMPTY)),
        "samequantum" => return Ok((u8::from(x.same_quantum(&y)).to_string(), Status::EMPTY)),
        "class" => {
            // The boundary between the classes depends on the context.
            let least = T::parse_quantum(&format!("1E{emin}")).map_err(|_| Missing::Narrow)?;
            let magnitude = x.try_abs().unwrap();
            let low = x.is_finite() && cx.compare(magnitude, least).is_sign_negative();
            let name = x.class();
            let name = if low {
                name.replace("Normal", "Subnormal")
            } else {
                name.into()
            };
            return Ok((name, Status::EMPTY));
        }
        _ => panic!("unhandled case: {}", case.line),
    };
    if !fits(&z, flags) {
        return Err(Missing::Narrow);
    }
    let compared = op.starts_with("compare");
    let z = z.exact().shifted(if compared { 0 } else { offset });
    let z = if compared && !z.is_nan() {
        z
    } else {
        c.round(&z)
    };
    if flags.contains(Status::INEXACT) && c.status().contains(Status::SUBNORMAL) {
        c.raise(Status::UNDERFLOW);
    }
    let text = deliver(&mut c, z, op, case.want).unwrap();
    Ok((text, c.status() | flags & !range))
}

/// A neighbor in a wider exponent range may land exactly on a subnormal
/// of the requested context. The step still raises all four conditions.
#[test]
fn next_toward_exact_subnormal() {
    let case = Case {
        line: "m117528",
        id: "m117528",
        op: "nexttoward".into(),
        args: &["-7566111E-15", "0E-14"],
        want: "-7.56611E-9",
        flags: Status::UNDERFLOW | Status::SUBNORMAL | Status::INEXACT | Status::ROUNDED,
        precision: 7,
        exponents: (-8, 9),
        rounding: Rounding::ZeroFiveUp,
        clamp: false,
        extended: true,
    };
    for got in [widened::<Bid32>(&case), widened::<Dpd32>(&case)] {
        assert_eq!(got, Ok((case.want.to_string(), case.flags)));
    }
}

#[test]
fn extreme_integer_operands() {
    let mut case = Case {
        line: "minimum integer",
        id: "min",
        op: "rescale".into(),
        args: &["1", "-9223372036854775808"],
        want: "NaN",
        flags: Status::INVALID_OPERATION,
        precision: 7,
        exponents: (-8, 9),
        rounding: Rounding::HalfEven,
        clamp: false,
        extended: true,
    };
    assert_eq!(widened::<Bid128>(&case), Err(Missing::Narrow));
    for op in ["scaleb", "shift", "rotate"] {
        case.op = op.into();
        assert_eq!(widened::<Bid128>(&case), Ok((case.want.into(), case.flags)));
    }
}

/// Replace redundant declets in a published word. Its length is that of the
/// hexadecimal digits of 32, 64 or 128 bits and a leading `#`.
fn canonical(word: &str) -> String {
    match word.len() {
        9 => Bid32::from_dpd_bits(u32::read(word).unwrap())
            .to_dpd_bits()
            .write(),
        17 => Bid64::from_dpd_bits(u64::read(word).unwrap())
            .to_dpd_bits()
            .write(),
        33 => Bid128::from_dpd_bits(u128::read(word).unwrap())
            .to_dpd_bits()
            .write(),
        _ => panic!("{word}"),
    }
}

/// Run every published vector on the BID and DPD kernels. A vector with the
/// limits of a format runs on that format. Every vector also runs on each
/// wider type that holds its operands and result.
#[test]
#[ignore = "requires the external GDA archive"]
fn native_words() {
    let mut failed = Failures::default();
    let (mut direct, mut wide) = (0, 0);
    let mut missing = BTreeMap::<Missing, Vec<String>>::new();
    let mut vectors = 0;
    visit(|case| {
        // The formats implement no simplified arithmetic.
        if !case.extended {
            return;
        }
        vectors += 1;
        let mut ran = false;
        let mut why = Missing::Narrow;
        macro_rules! on {
            ($($t:ident),*) => {$({
                let limits = (<$t>::DIGITS, (<$t>::EMIN, <$t>::EMAX));
                let exact = if limits == (case.precision, case.exponents) {
                    native::<$t>(case)
                } else {
                    None
                };
                // Only the DPD word itself keeps redundant declets.
                let dpd = exact.is_some() && <$t>::ONE.to_bits() == <$t>::ONE.to_dpd_bits();
                let result = match exact {
                    Some(z) => {
                        direct += 1;
                        Ok(z)
                    }
                    None => widened::<$t>(case).inspect(|_| wide += 1),
                };
                match result {
                    Ok((got, flags)) => {
                        ran = true;
                        let want = if case.want.starts_with('#') {
                            let want = case.want.to_ascii_uppercase();
                            if dpd { want } else { canonical(&want) }
                        } else if let Some((w, _)) = case.want.split_once('#') {
                            format!("{w}#{}", operand(case.want).unwrap())
                        } else {
                            case.want.into()
                        };
                        if got != want || flags != case.flags {
                            failed.add(case, concat!(stringify!($t), " "), &got, flags);
                        }
                    }
                    Err(e) => why = why.max(e),
                }
            })*};
        }
        on!(
            Bid32, Dpd32, Bid64, Dpd64, Bid96, Dpd96, Bid128, Dpd128, Bid256, Dpd256
        );
        if !ran {
            // Another type always takes what the format itself cannot hold.
            let pinned = env::var_os("PINNED_DEC_TEST").is_some();
            // Precision and exponents of decimal32, decimal64 and decimal128.
            let format = matches!(
                (case.precision, case.exponents),
                (7, (-95, 96)) | (16, (-383, 384)) | (34, (-6143, 6144))
            );
            assert!(
                !(pinned && format) || why == Missing::Absent,
                "{}",
                case.line
            );
            missing.entry(why).or_default().push(case.line.into());
        }
    });
    eprintln!(
        "Ran {vectors} vectors {direct} times in their format and {wide} times in a wider one"
    );
    for (why, lines) in &missing {
        eprintln!("{why:?}: {}", lines.len());
        if env::var_os("VERBOSE").is_some() {
            eprintln!("{}", lines.join("\n"));
        }
    }
    eprintln!("Failed {:?}", failed.0);
    if env::var_os("PINNED_DEC_TEST").is_some() {
        // Counted when this test was written. A higher number means that more
        // vectors are skipped. Every one of these also runs on the context,
        // in the test above.
        let count = |why| missing.get(&why).map_or(0, Vec::len);
        assert_eq!(vectors, 65127);
        assert_eq!(count(Missing::Narrow), 2388);
        assert_eq!(count(Missing::Forbidden), 20);
        assert_eq!(count(Missing::Absent), 141);
    }
    assert!(direct > 0);
    assert!(failed.0.is_empty());
}
