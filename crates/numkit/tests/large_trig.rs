//! Radian reduction across the end of the fixed reciprocal table.
//! References from MPFR 4.2.2. Import the exact integer m * 10^e at
//! its full bit length, evaluate at 512 bits, then round to decimal.
//! The near-pole coefficient is a continued-fraction denominator of
//! 2 * 10^33000 / pi. Its cosine is positive and about 1.36e-70.
use numkit::{Bid256, ConversionError, Dpd256, Rounding, Scaled96, Scaled128, Scaled256, Status};

#[test]
fn table_edge() {
    let x = Bid256::parse_exact("1e32840").unwrap();
    assert_eq!(
        x.sin_round(Rounding::HalfEven),
        (
            Bid256::parse_exact(
                "-0.7852078777145254885707805707593624620112154333012724154713874538186861"
            )
            .unwrap(),
            Status::INEXACT | Status::ROUNDED
        )
    );
    assert_eq!(
        Dpd256::MAX.cos_pi_round(Rounding::HalfEven),
        (Dpd256::ONE, Status::EMPTY)
    );
}

#[test]
fn coefficient_windows() {
    // The two sides of the 128-bit cutoff have different window lengths.
    let f = Status::INEXACT | Status::ROUNDED;
    for (arg, expected) in [
        (
            "340282366920938463463374607431768211455e32840",
            "-0.1882991250881900269560270208747793021978598307273534902685915047773373",
        ),
        (
            "340282366920938463463374607431768211456e32790",
            "0.5969465027805059501500421219039419388584117203713893795838900247439321",
        ),
    ] {
        let x = Bid256::parse_exact(arg).unwrap();
        assert_eq!(
            x.sin_round(Rounding::HalfEven),
            (Bid256::parse_exact(expected).unwrap(), f)
        );
    }
    let y = Bid256::parse_exact("340282366920938463463374607431768211456e32791").unwrap();
    #[cfg(feature = "alloc")]
    assert_eq!(
        y.sin_round(Rounding::HalfEven),
        (
            Bid256::parse_exact(
                "-0.1134665541380286162365526244373778166974243734339801157226646513233980"
            )
            .unwrap(),
            f
        )
    );
    #[cfg(not(feature = "alloc"))]
    assert_eq!(y.try_sin(), Err(ConversionError::Range));
}

#[test]
fn runtime_scales_have_a_budget() {
    assert_eq!(
        Scaled96::new(1, -1_572_865).unwrap().try_cos(),
        Err(ConversionError::Range)
    );
    assert_eq!(
        Scaled128::new(10, -1_572_864).try_tan(),
        Err(ConversionError::Range)
    );
    assert_eq!(
        Scaled256::from_i128(1, i32::MIN).try_sin_cos(),
        Err(ConversionError::Range)
    );
}

#[cfg(not(feature = "alloc"))]
#[test]
fn no_table_digits() {
    let x = Bid256::parse_exact("1e32841").unwrap();
    let ((s, sf), (c, cf)) = x.sin_cos_round(Rounding::HalfEven);
    assert!(s.is_nan() && c.is_nan());
    assert_eq!(
        (sf, cf),
        (Status::INSUFFICIENT_STORAGE, Status::INSUFFICIENT_STORAGE)
    );
    assert_eq!(x.try_tan(), Err(ConversionError::Range));
    assert_eq!(
        Scaled96::new(1, -33000).unwrap().try_sin(),
        Err(ConversionError::Range)
    );
    assert_eq!(
        Scaled128::new(1, -33000).try_cos(),
        Err(ConversionError::Range)
    );
    assert_eq!(
        Scaled256::from_i128(1, -33000).try_sin_cos(),
        Err(ConversionError::Range)
    );
}

#[cfg(feature = "alloc")]
#[test]
fn directed_and_negative() {
    let x = Bid256::parse_exact("1e32841").unwrap();
    let f = Status::INEXACT | Status::ROUNDED;
    assert_eq!(
        x.sin_round(Rounding::Floor),
        (
            Bid256::parse_exact(
                "-0.3843100664993153173183138893516075349565144934291066487128478900574239"
            )
            .unwrap(),
            f
        )
    );
    assert_eq!(
        (-x).cos_round(Rounding::Ceiling),
        (
            Bid256::parse_exact(
                "-0.9232040797068066675777134650789022266838204712035544615919751945682760"
            )
            .unwrap(),
            f
        )
    );
    assert_eq!(
        (-x).tan_round(Rounding::HalfEven),
        (
            Bid256::parse_exact(
                "-0.4162785617470033451898028576141391089113898415035443664661080405282424"
            )
            .unwrap(),
            f
        )
    );
}

#[cfg(feature = "alloc")]
#[test]
fn near_pole() {
    let x = Dpd256::parse_exact(
        "5663070068480535443168035392373115737729416826353876955399358661382106e33000",
    )
    .unwrap();
    let f = Status::INEXACT | Status::ROUNDED;
    let ((s, sf), (c, cf)) = x.sin_cos_round(Rounding::HalfEven);
    assert_eq!((s, sf), (-Dpd256::ONE, f));
    assert_eq!(
        (c, cf),
        (
            Dpd256::parse_exact(
                "1.359369483696269809185103071259659093302384144613141432689829717469537E-70"
            )
            .unwrap(),
            f
        )
    );
    assert_eq!(
        x.tan_round(Rounding::HalfEven),
        (
            Dpd256::parse_exact(
                "-7356351690939051639613242805882781212379681450205007944568641862552836"
            )
            .unwrap(),
            f
        )
    );
}

#[cfg(feature = "alloc")]
#[test]
fn runtime_scales() {
    assert_eq!(
        Scaled96::new(1, -33000).unwrap().try_sin(),
        Ok("-0.9672146315968141543541865619".parse().unwrap())
    );
    assert_eq!(
        Scaled128::new(1, -33000).try_tan(),
        Ok("-3.8085262274006150500796597824790080347".parse().unwrap())
    );
    assert_eq!(
        Scaled256::from_i128(1, -33000).try_sin_cos(),
        Ok((
            "-0.9672146315968141543541865618793267797562580417664612935268133182448444842529"
                .parse()
                .unwrap(),
            "0.25396034419774886280313326185292401380766058689914642736347286997296233679468"
                .parse()
                .unwrap()
        ))
    );
}

#[cfg(feature = "alloc")]
#[test]
fn arbitrary_precision() {
    use numkit::{Context, Decimal};
    let mut cx = Context::new(80).unwrap();
    let x = Decimal::new(1, -100001);
    let (s, c) = cx.sin_cos(&x);
    assert_eq!(
        s,
        "-0.98719346956626155003319231626771665747569874462406154110987704239616987150769547"
            .parse::<Decimal>()
            .unwrap()
    );
    assert_eq!(
        c,
        "-0.15952759524836645265194898246334416228823678582426303807367673068961872685314453"
            .parse::<Decimal>()
            .unwrap()
    );
    assert_eq!(cx.clear_status(), Status::INEXACT | Status::ROUNDED);
    // Storing the same value in the coefficient must not require a
    // hundred thousand places throughout the trigonometric series.
    let long = format!("1{}.{}", "0".repeat(1024), "0".repeat(300));
    let long = long.parse::<Decimal>().unwrap();
    assert_eq!(cx.tan(&long), cx.tan(&Decimal::new(1, -1024)));
    assert_eq!(cx.clear_status(), Status::INEXACT | Status::ROUNDED);
    assert!(cx.sin(&Decimal::new(1, i32::MIN)).is_nan());
    assert_eq!(cx.status(), Status::INSUFFICIENT_STORAGE);
}

#[cfg(feature = "alloc")]
#[test]
fn largest_finite() {
    let f = Status::INEXACT | Status::ROUNDED;
    let ((s, sf), (c, cf)) = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(|| Dpd256::MAX.sin_cos_round(Rounding::Floor))
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(
        (s, sf),
        (
            Dpd256::parse_exact(
                "-0.2151474439718856394223145168048242390020793574495982858964597205714124"
            )
            .unwrap(),
            f
        )
    );
    assert_eq!(
        (c, cf),
        (
            Dpd256::parse_exact(
                "0.9765815774180692221170144491362222150349749543680463793760354603462624"
            )
            .unwrap(),
            f
        )
    );
}

#[cfg(feature = "alloc")]
#[test]
fn independent_extreme_inputs() {
    let f = Status::INEXACT | Status::ROUNDED;
    // A million-place shift and the largest adjusted exponent, including
    // a negative coefficient and a value clamped to the top quantum.
    for (input, s, c, t) in [
        (
            "-870955157319035460848404558789e1000000",
            "-0.5260549256142482686163886155877872368816667120731395200856493873258802",
            "0.8504505954122130667073206752531817559785684696683479663298937927566849",
            "-0.6185602414203374795184788609085030143676337972086822173065135192561686",
        ),
        (
            "1e1572864",
            "-0.7925349179502028754300524648861889445989734916406119596693014756556509",
            "0.6098265358523398955953886614432576427029179774244392715460750302844234",
            "-1.299607136384276660721652695715848447807965728041074964991654648618169",
        ),
        (
            "9999999999999999999999999999999999999999999999999999999999999999999999e1572795",
            "-0.2151474439718856394223145168048242390020793574495982858964597205714123",
            "0.9765815774180692221170144491362222150349749543680463793760354603462625",
            "-0.2203066788754117543195146974159770373925326778311951308507614913656429",
        ),
    ] {
        let x = Bid256::parse_exact(input).unwrap();
        let s = (Bid256::parse_exact(s).unwrap(), f);
        let c = (Bid256::parse_exact(c).unwrap(), f);
        assert_eq!(x.sin_cos_round(Rounding::HalfEven), (s, c));
        assert_eq!(x.sin_round(Rounding::HalfEven), s);
        assert_eq!(x.cos_round(Rounding::HalfEven), c);
        assert_eq!(
            x.tan_round(Rounding::HalfEven),
            (Bid256::parse_exact(t).unwrap(), f)
        );
    }
}

#[cfg(feature = "alloc")]
#[test]
fn all_alignments_against_extended_precision() {
    use numkit::Context;
    // The fixed kernel uses 210 reciprocal digits and 128 fractional
    // places. Cross-check against the longer window and BigInt series.
    let modes = [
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
    for (exp, mode) in (1_572_777..=1_572_795).zip(modes.into_iter().cycle()) {
        let m = if exp % 2 == 0 { i128::MIN } else { i128::MAX };
        let x = Bid256::parse_exact(&format!("{m}e{exp}")).unwrap();
        let mut cx = Context::DECIMAL256.with_rounding(mode);
        let (s, c) = cx.sin_cos(&x);
        let t = cx.tan(&x);
        let f = Status::ROUNDED | Status::INEXACT;
        assert_eq!(cx.status(), f);
        let ((a, af), (b, bf)) = x.sin_cos_round(mode);
        let (z, zf) = x.tan_round(mode);
        assert_eq!(
            (a.to_decimal(), b.to_decimal(), z.to_decimal()),
            (s, c, t),
            "exp={exp}"
        );
        assert_eq!((af, bf, zf), (f, f, f));
    }
}
