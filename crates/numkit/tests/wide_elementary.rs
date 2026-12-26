//! Elementary functions next to zeros, extrema and poles, where the
//! 128-place workspace alone loses the leading digits of 70- and 77-digit
//! results. References come from mpmath with 400 digits.
#![cfg(test)]

use core::{fmt::Debug, str::FromStr};

use numkit::{
    Bid64, Bid128, Bid256, DecimalExp, DecimalExpRound, DecimalHyperbolic, DecimalHyperbolicRound,
    DecimalTrig, DecimalTrigRound, Dpd256, Rounding, Scaled128, Scaled256, Status,
};

/// Evaluate a generic function by name.
fn apply<T>(op: &str, x: &T) -> T
where
    T: DecimalExp + DecimalTrig + DecimalHyperbolic,
{
    match op {
        "sin" => x.try_sin(),
        "cos" => x.try_cos(),
        "tan" => x.try_tan(),
        "sinh" => x.try_sinh(),
        "tanh" => x.try_tanh(),
        "exp_m1" => x.try_exp_m1(),
        "ln_1p" => x.try_ln_1p(),
        "ln" => x.try_ln(),
        "log2" => x.try_log2(),
        "log10" => x.try_log10(),
        "acos" => x.try_acos(),
        "acosh" => x.try_acosh(),
        "sin_pi" => x.try_sin_pi(),
        "cos_pi" => x.try_cos_pi(),
        "atan" => x.try_atan(),
        _ => panic!("unknown operation {op}"),
    }
    .unwrap()
}

/// Require every digit of the reference.
fn check<T>(vectors: &[(&str, &str, &str)])
where
    T: DecimalExp + DecimalTrig + DecimalHyperbolic + FromStr + PartialEq + Debug,
    T::Err: Debug,
{
    for (op, x, want) in vectors {
        let z = apply(op, &x.parse::<T>().unwrap());
        assert_eq!(z, want.parse().unwrap(), "{op}({x})");
    }
}

/// Parse a literal in a test.
fn n<T: FromStr<Err: Debug>>(s: &str) -> T {
    s.parse().unwrap()
}

#[test]
fn decimal256() {
    let vectors = [
        (
            "sin",
            "3.141592653589793238462643383279502884197169399375105820974944592307816",
            "4.062862089986280348253421170679821480865132823066470938446095505822317e-70",
        ),
        (
            "cos",
            "1.570796326794896619231321691639751442098584699687552910487472296153908",
            "2.031431044993140174126710585339910740432566411533235469223047752911159e-70",
        ),
        (
            "tan",
            "1.570796326794896619231321691639751442098584699687552910487472296153908",
            "4.922638169110863637843690005948841193518463328894028271294106990295721e69",
        ),
        (
            "tan",
            "3.141592653589793238462643383279502884197169399375105820974944592307816",
            "-4.062862089986280348253421170679821480865132823066470938446095505822317e-70",
        ),
        (
            "sinh",
            "6e-34",
            "6.00000000000000000000000000000000000000000000000000000000000000000036e-34",
        ),
        ("tanh", "1.8e-60", "1.8e-60"),
        (
            "exp_m1",
            "2e-65",
            "2.00000000000000000000000000000000000000000000000000000000000000002e-65",
        ),
        (
            "ln_1p",
            "-3e-61",
            "-3.00000000000000000000000000000000000000000000000000000000000045e-61",
        ),
        (
            "ln",
            "1.000000000000000000000000000000000000000000000000000000000001",
            "9.999999999999999999999999999999999999999999999999999999999995e-61",
        ),
        (
            "log2",
            "0.9999999999999999999999999999999999999999999999999999999999999",
            "-1.442695040888963407359924681001892137426645954152985934135449479065861e-61",
        ),
        (
            "log10",
            "1.0000000000000000000000000000000000000000000000000000007",
            "3.040061373322762793557902432416235576060779040625665961737155001498086e-55",
        ),
        (
            "acos",
            "0.999999999999999999999999999999999999999999999999999999999999999999999",
            "4.472135954999579392818347337462552470881236719223051448541794490821042e-35",
        ),
        (
            "acosh",
            "1.000000000000000000000000000000000000000000000000000000000018",
            "5.999999999999999999999999999999999999999999999999999999999991e-30",
        ),
        (
            "sin_pi",
            "1.000000000000000000000000000000000000000000000000000000000000003",
            "-9.424777960769379715387930149838508652591508198125317462924833776923449e-63",
        ),
        (
            "cos_pi",
            "0.500000000000000000000000000000000000000000000000000000000001",
            "-3.141592653589793238462643383279502884197169399375105820974944592307816e-60",
        ),
        (
            "atan",
            "1.5e-34",
            "1.499999999999999999999999999999999999999999999999999999999999999999989e-34",
        ),
    ];
    check::<Bid256>(&vectors);
    check::<Dpd256>(&vectors);
}

#[test]
fn scaled256() {
    check::<Scaled256>(&[
        (
            "sin",
            "3.141592653589793238462643383279502884197169399375105820974944592307816406286",
            "2.0899862803482534211706798214808651328230664709384460955058223172535940812848e-76",
        ),
        (
            "cos",
            "1.570796326794896619231321691639751442098584699687552910487472296153908203143",
            "1.0449931401741267105853399107404325664115332354692230477529111586267970406424e-76",
        ),
        (
            "ln",
            "1.000000000000000000000000000000000000000000000000000000000000000000000000001",
            "9.999999999999999999999999999999999999999999999999999999999999999999999999995e-76",
        ),
        (
            "ln",
            "0.999999999999999999999999999999999999999999999999999999999999999999999999999",
            "-1.0000000000000000000000000000000000000000000000000000000000000000000000000005e-75",
        ),
        (
            "log10",
            "1.000000000000000000000000000000000000000000000000000000000001",
            "4.3429448190325182765112891891660508229439700580366656611445356601862369758296e-61",
        ),
        (
            "log2",
            "0.9999999999999999999999999999999999999999999999999999999999999999999999",
            "-1.4426950408889634073599246810018921374266459541529859341354494069311092913159e-70",
        ),
        (
            "exp_m1",
            "-3e-44",
            "-2.999999999999999999999999999999999999999999955e-44",
        ),
        (
            "sin_pi",
            "2.00000000000000000000000000000000000000000000000000000000000000000000001",
            "3.1415926535897932384626433832795028841971693993751058209749445923078164062862e-71",
        ),
        (
            "sinh",
            "6e-38",
            "6.000000000000000000000000000000000000000000000000000000000000000000000000004e-38",
        ),
        (
            "ln_1p",
            "1e42",
            "9.670857390574991872875564109674329671924626352240846499339977184063804960645e1",
        ),
    ]);
}

/// A large exponent magnifies any relative error in the logarithm.
#[test]
fn compound_growth() {
    for (x, y, z) in [
        (
            "1.000000000000000000000000000000000000000000000000000000000000000000001",
            "1e69",
            "2.718281828459045235360287471352662497757247093699959574966967627724075",
        ),
        (
            "0.999999999999999999999999999999999999999999999999999999999999",
            "-2.5e60",
            "1.218249396070347343807017595116796618318276779006316131156041356995564e1",
        ),
    ] {
        assert_eq!(n::<Bid256>(x).try_pow(&n(y)), Ok(n(z)));
        assert_eq!(n::<Dpd256>(x).try_pow(&n(y)), Ok(n(z)));
    }
    for (x, y, z) in [
        (
            "1.000000000000000000000000000000000000000000000000000000000000000000000000001",
            "4e75",
            "5.4598150033144239078110261202860878402790737038614068725826593958553662099827e1",
        ),
        (
            "0.99999999999999999999999999999999999999999999999999",
            "7e51",
            "3.9754497359086468077890997537948254523324502696224018834338925171425274759903e-31",
        ),
    ] {
        assert_eq!(n::<Scaled256>(x).try_pow(&n(y)), Ok(n(z)));
    }
    let x: Bid256 = n("1.000000000000000000000000000000000000000000000000000000000003");
    let base: Bid256 = n("0.9999999999999999999999999999999999999999999999999999999999");
    assert_eq!(
        x.try_log(&base),
        Ok(n(
            "-2.9999999999999999999999999999999999999999999999999999999998455e-2"
        ))
    );
}

/// The compact runtime scale has the same loss just above its cutoff.
#[test]
fn compact_exp_m1() {
    let x: Scaled128 = n("-2e-45");
    assert_eq!(x.try_exp_m1(), Ok(x));
}

/// The first correction that is not representable decides each direct
/// tie, so the two directed results must be adjacent.
#[test]
fn adjacent_bounds() {
    fn bounds<T>(places: core::ops::Range<i32>)
    where
        T: DecimalExpRound + DecimalTrigRound + DecimalHyperbolicRound + FromStr + Debug,
        T::Err: Debug,
    {
        let undecided = Status::INSUFFICIENT_STORAGE;
        type Op<T> = fn(T, Rounding) -> (T, Status);
        let ops: [(&str, Op<T>); 14] = [
            ("exp", T::exp_round),
            ("exp2", T::exp2_round),
            ("exp_m1", T::exp_m1_round),
            ("ln_1p", T::ln_1p_round),
            ("sin", T::sin_round),
            ("cos", T::cos_round),
            ("tan", T::tan_round),
            ("sin_pi", T::sin_pi_round),
            ("sinh", T::sinh_round),
            ("cosh", T::cosh_round),
            ("tanh", T::tanh_round),
            ("asin", T::asin_round),
            ("atan", T::atan_round),
            ("asinh", T::asinh_round),
        ];
        for e in places {
            for m in ["1", "-1", "6", "1.8", "-7.3"] {
                let x = format!("{m}e-{e}").parse::<T>().unwrap();
                for (name, f) in ops {
                    let (lo, a) = f(x, Rounding::Floor);
                    let (hi, b) = f(x, Rounding::Ceiling);
                    assert!(!(a | b).contains(undecided), "{name}({x:?})");
                    assert_eq!(lo.next_up(), hi, "{name}({x:?})");
                }
                let (lo, a) = x.atan2_round(n::<T>("8"), Rounding::Floor);
                let (hi, b) = x.atan2_round(n::<T>("8"), Rounding::Ceiling);
                assert!(!(a | b).contains(undecided));
                assert_eq!(lo.next_up(), hi, "atan2({x:?}, 8)");
            }
        }
    }
    bounds::<Bid64>(1..40);
    bounds::<Bid128>(1..60);
    bounds::<Bid256>(1..90);
    bounds::<Dpd256>(1..90);
}

/// Both components share the reduction next to an axis.
#[test]
fn paired_axis() {
    fn pair<T: DecimalTrigRound + Debug>(x: T) {
        for mode in [Rounding::HalfEven, Rounding::Floor, Rounding::Ceiling] {
            let (s, c) = x.sin_cos_round(mode);
            assert_eq!(s, x.sin_round(mode));
            assert_eq!(c, x.cos_round(mode));
            assert!(!(s.1 | c.1).contains(Status::INSUFFICIENT_STORAGE));
        }
    }
    let pi = Bid256::try_pi().unwrap();
    pair(pi);
    pair(pi / n::<Bid256>("2"));
    pair(-pi);
    pair(n::<Dpd256>("1e-60"));
}
