//! Decimal128 Gaussian tails. Reference values generated with mpmath 1.3.0
//! using nstr(erfc(mpf(x)), 34) at both 150 and 250 decimal digits.
use decimal::{Bid128, Dpd128};

const TAILS: [(&str, &str); 8] = [
    ("8", "1.122429717298292707996788844317028e-29"),
    ("9", "4.137031746513810238053903467362525e-37"),
    ("10", "2.088487583762544757000786294957789e-45"),
    ("12", "1.356261169205904212780306156590418e-64"),
    ("16", "2.328485751571530693364872854573443e-113"),
    ("24", "1.648982583151933514218512437543747e-252"),
    ("32", "3.376865917445801914288918044928319e-447"),
    ("64", "1.188486397945953188532361327118202e-1781"),
];

#[test]
fn tails() {
    macro_rules! check {
        ($t:ident) => {{
            for (arg, answer) in TAILS {
                let x = arg.parse::<$t>().unwrap();
                let want = answer.parse::<$t>().unwrap();
                assert_eq!(x.const_try_erfc().unwrap().to_bits(), want.to_bits());
                assert_eq!(x.try_erfc().unwrap().to_bits(), want.to_bits());
                for a in [x, -x] {
                    assert_eq!(
                        a.const_try_erf().unwrap().to_bits(),
                        a.try_erf().unwrap().to_bits()
                    );
                    assert_eq!(
                        a.const_try_erfc().unwrap().to_bits(),
                        a.try_erfc().unwrap().to_bits()
                    );
                }
            }
        }};
    }
    check!(Bid128);
    check!(Dpd128);
}

#[test]
fn const_tail() {
    const ARG: Bid128 = match Bid128::const_parse_quantum("32") {
        Ok(x) => x,
        Err(_) => unreachable!(),
    };
    const VALUE: Result<Bid128, decimal::ConversionError> = ARG.const_try_erfc();
    assert_eq!(VALUE.unwrap(), TAILS[6].1.parse::<Bid128>().unwrap());
}

/// The first 100 digits by mpmath at 400 decimal digits.
#[cfg(feature = "alloc")]
#[test]
fn long_tails() {
    use decimal::{Context, Decimal, Rounding};

    for (arg, answer) in [
        (
            "15.25",
            "3.686515149230813465764332211389301971017745104762619509748327916164871356710405382024314642341732476e-103",
        ),
        (
            "20",
            "5.395865611607900928934999167905345604088272670923605283470103784913018763156669933335430742402343710e-176",
        ),
        (
            "40",
            "1.896961059966276509268278259713415434936907563929186183462834752900411805205111886605256690776760041e-697",
        ),
        (
            "300",
            "5.901060993708933363917350229301693984080609260338752956565103851106968188550473621178661365647900415e-39090",
        ),
    ] {
        let x: Decimal = arg.parse().unwrap();
        let want: Decimal = answer.parse().unwrap();
        for p in [1, 16, 34, 35, 71, 98] {
            for mode in [Rounding::HalfEven, Rounding::Down, Rounding::Up] {
                let mut c = Context::new(p).unwrap().with_rounding(mode);
                assert_eq!(c.erfc(&x), c.round(&want), "erfc({arg}) {p} {mode:?}");
            }
        }
    }
}
