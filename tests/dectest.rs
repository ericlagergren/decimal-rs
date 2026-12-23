//! Run with DEC_TEST_DIR pointing at the extracted GDA test archive.

use std::{collections::BTreeMap, env, fs};

use decimal::{Context, Decimal, Decimal32, Decimal64, Decimal128, Rounding, Status};

fn operand(v: &str) -> Option<Decimal> {
    if let Some((width, s)) = v.split_once('#').filter(|(a, _)| !a.is_empty()) {
        return Some(match width {
            "32" => s.parse::<Decimal32>().ok()?.into(),
            "64" => s.parse::<Decimal64>().ok()?.into(),
            "128" => s.parse::<Decimal128>().ok()?.into(),
            _ => return None,
        });
    }
    if let Some(hex) = v.strip_prefix('#') {
        return Some(match hex.len() {
            8 => Decimal32::from_dpd_bits(u32::from_str_radix(hex, 16).ok()?).into(),
            16 => Decimal64::from_dpd_bits(u64::from_str_radix(hex, 16).ok()?).into(),
            32 => Decimal128::from_dpd_bits(u128::from_str_radix(hex, 16).ok()?).into(),
            _ => return None,
        });
    }
    v.parse().ok()
}

fn run(c: &mut Context, op: &str, args: &[&str], want: &str, ext: bool) -> Option<String> {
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
            9 => format!(
                "#{:08X}",
                Decimal32::round_from(&z, c.rounding).0.to_dpd_bits()
            ),
            17 => format!(
                "#{:016X}",
                Decimal64::round_from(&z, c.rounding).0.to_dpd_bits()
            ),
            33 => format!(
                "#{:032X}",
                Decimal128::round_from(&z, c.rounding).0.to_dpd_bits()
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

#[test]
#[ignore = "requires the external GDA archive"]
fn dectest() {
    let mut files = fs::read_dir(env::var("DEC_TEST_DIR").unwrap())
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect::<Vec<_>>();
    files.sort();
    let mut tested = 0;
    let mut conditions_only = 0;
    let mut errata = 0;
    let mut failed = BTreeMap::new();
    let mut file_count = 0;
    for path in files {
        if !path.to_string_lossy().ends_with(".decTest") {
            continue;
        }
        file_count += 1;
        let (mut p, mut min, mut max, mut r, mut clamp, mut ext) =
            (9, -999999999, 999999999, Rounding::HalfUp, false, true);
        for line in String::from_utf8_lossy(&fs::read(&path).unwrap()).lines() {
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
            let expected = v[i + 1];
            let normalized = if expected.contains('#') && !expected.starts_with('#') {
                operand(expected).map(|d| format!("{}#{d}", expected.split_once('#').unwrap().0))
            } else {
                None
            };
            let want = normalized.as_deref().unwrap_or(expected);
            assert!(!ext || want != "?", "unsupported vector: {line}");
            let mut c = Context::new_gda(p)
                .unwrap()
                .with_exponents(min, max)
                .unwrap()
                .with_rounding(r)
                .with_clamp(clamp);
            let Some(got) = run(&mut c, &arg, &v[2..i], want, ext) else {
                panic!("unhandled case in {}: {line}", path.display());
            };
            let mut flags = Status::EMPTY;
            for flag in &v[i + 2..] {
                flags |= match flag.to_ascii_lowercase().as_str() {
                    "invalid_context" => Status::INVALID_CONTEXT,
                    "clamped" => Status::CLAMPED,
                    "conversion_syntax" => Status::CONVERSION_SYNTAX,
                    "division_by_zero" => Status::DIVISION_BY_ZERO,
                    "division_impossible" => {
                        Status::DIVISION_IMPOSSIBLE | Status::INVALID_OPERATION
                    }
                    "division_undefined" => Status::DIVISION_UNDEFINED | Status::INVALID_OPERATION,
                    "inexact" => Status::INEXACT,
                    "lost_digits" => Status::LOST_DIGITS,
                    "invalid_operation" => Status::INVALID_OPERATION,
                    "overflow" => Status::OVERFLOW,
                    "rounded" => Status::ROUNDED,
                    "subnormal" => Status::SUBNORMAL,
                    "underflow" => Status::UNDERFLOW,
                    _ => panic!("unknown flag {line}"),
                }
            }
            tested += 1;
            conditions_only += usize::from(want == "?");
            // The two archives disagree. Only accept the corrected reference
            // on the hash-pinned subset suite, after checking the full input.
            let want = if env::var_os("PINNED_SUBSET").is_some()
                && !ext
                && v[0] == "ln116"
                && arg == "ln"
                && p == 17
                && v[2..i] == ["0.99999991000000405"]
                && want == "-8.9999999999999879E-8"
            {
                errata += 1;
                eprintln!("ln116: subset reference {want}, extended lnx116 -8.9999999999999878E-8");
                "-8.9999999999999878E-8"
            } else {
                want
            };
            if !(want == "?"
                || got == want
                || want.starts_with('#') && got.eq_ignore_ascii_case(want))
                || flags != c.status()
            {
                let n = failed.entry(arg).or_insert(0);
                *n += 1;
                if *n <= 10 || env::var_os("VERBOSE").is_some() {
                    eprintln!("{line} | {got} {:?} [p={p}, {r:?}]", c.status())
                }
            }
        }
    }
    eprintln!(
        "Ran {tested} in {file_count} files ({conditions_only} flags only, {errata} errata), failed {failed:?}"
    );
    if env::var_os("PINNED_DEC_TEST").is_some() {
        assert_eq!(file_count, 144);
        assert_eq!(tested, 65127);
    }
    if env::var_os("PINNED_SUBSET").is_some() {
        assert_eq!(
            (file_count, tested, conditions_only, errata),
            (32, 16164, 1361, 1)
        );
    }
    assert!(tested > 0);
    assert!(failed.is_empty());
}
