//! Operators agree with the checked methods and panic where those fail.
use core::{fmt::Debug, ops};
use std::panic::{AssertUnwindSafe, catch_unwind};

use numkit::{
    Ball, Bid64, Bits96, Compact64, Complex, ConversionError, DotNetDecimal, Dpd, Dual, Finite,
    Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Interval, Numeric, Rational32, Rational64,
    Rational128, Rational256, Rounding::HalfEven, Scaled96, Scaled128, Scaled256, Status, Total,
    d64, dec,
};

/// The message of a panic, or the value.
fn run<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|e| match e.downcast::<String>() {
        Ok(s) => *s,
        Err(e) => e
            .downcast::<&str>()
            .map_or_else(|_| String::new(), |s| (*s).into()),
    })
}

/// Compare all six forms of one operator with the checked result.
macro_rules! same {
    ($a:expr, $b:expr, $op:tt, $assign:tt, $want:expr) => {{
        let (a, b) = (&$a, &$b);
        let want: Result<_, ConversionError> = $want;
        let show = |x| format!("{x:?}");
        let forms = [
            run(|| a.clone() $op b.clone()),
            run(|| a.clone() $op b),
            run(|| a $op b.clone()),
            run(|| a $op b),
            run(|| { let mut z = a.clone(); z $assign b.clone(); z }),
            run(|| { let mut z = a.clone(); z $assign b; z }),
        ];
        for z in forms {
            match (&want, z) {
                (Ok(x), Ok(z)) => assert_eq!(show(z), show(x.clone()), "{a:?} {} {b:?}", stringify!($op)),
                (Err(ConversionError::DivisionByZero), Err(s)) => assert!(s.contains("divide by zero"), "{s}"),
                (Err(ConversionError::Range), Err(s)) => assert!(s.contains("overflow"), "{s}"),
                (Err(_), Err(_)) => {}
                (x, z) => panic!("{a:?} {} {b:?}: {x:?} {z:?}", stringify!($op)),
            }
        }
    }};
}

/// Both limits, zero, signs and ties.
macro_rules! fixed {
    ($($t:ty),+ $(,)?) => {$({
        type T = $t;
        let parse = |s: &str| s.parse::<T>().unwrap();
        let values = [T::MAX, T::MIN, parse("0"), parse("1"), parse("-3"), parse("0.05"), parse("-2.5"), parse("7.25")];
        for a in values {
            for b in values {
                same!(a, b, +, +=, a.checked_add(b));
                same!(a, b, -, -=, a.checked_sub(b));
                same!(a, b, *, *=, a.checked_mul(b, HalfEven));
                same!(a, b, /, /=, a.checked_div(b, HalfEven));
                same!(a, b, %, %=, a.checked_rem(b));
            }
            assert_eq!(run(|| -a).ok(), a.checked_neg().ok());
            assert_eq!(run(|| -&a).ok(), a.checked_neg().ok());
        }
        let xs = [parse("1.5"), parse("2"), parse("-4")];
        assert_eq!(xs.iter().sum::<T>(), parse("-0.5"));
        assert_eq!(xs.into_iter().sum::<T>(), parse("-0.5"));
        assert_eq!(xs.iter().product::<T>(), parse("-12"));
        assert_eq!(xs.into_iter().product::<T>(), parse("-12"));
        assert_eq!([T::MAX; 0].iter().sum::<T>(), parse("0"));
        assert_eq!([T::MAX; 0].into_iter().product::<T>(), parse("1"));
        assert!(run(|| [T::MAX, T::MAX].iter().sum::<T>()).is_err());
    })+};
}

#[test]
fn fixed_point() {
    fixed!(
        Fixed32<2>, Fixed64<2>, Fixed96<2>, Fixed128<2>, Fixed256<2>,
        Numeric<5, 2>, Numeric<18, 2>, Numeric<38, 2>, Numeric<76, 2>,
        Compact64, Scaled96, Scaled128, Scaled256,
    );
}

/// The operator rounds once at the declared scale. An empty product needs
/// one, which some scales cannot store.
#[test]
fn fixed_rounding_and_identities() {
    type Cents = Fixed64<2>;
    let c = Cents::from_raw;
    assert_eq!(c(5) * c(10), c(0));
    assert_eq!(c(15) * c(10), c(2));
    assert_eq!(c(100) / c(300), c(33));
    assert_eq!(c(-725) % c(200), c(-125));
    type Thousands = Fixed64<-3>;
    let two = Thousands::from_raw(2);
    assert_eq!([two].into_iter().product::<Thousands>(), two);
    assert!(
        run(|| [two; 0].iter().product::<Thousands>())
            .unwrap_err()
            .contains("inexact")
    );
    // An enclosure only has to contain one.
    let empty: [Interval<Thousands>; 0] = [];
    assert_eq!(
        empty.iter().product::<Interval<Thousands>>().bounds(),
        (Thousands::ZERO, Thousands::from_raw(1))
    );
}

#[test]
fn bounded_rationals() {
    macro_rules! check {
        ($($t:ident)+) => {$({
            let r = |n: i32, d: u32| $t::new(n.into(), d.into()).unwrap();
            let values = [r(0, 1), r(1, 1), r(-2, 3), r(5, 4), r(i32::MAX, 1), r(i32::MIN, 1), r(1, u32::MAX)];
            for a in values {
                for b in values {
                    same!(a, b, +, +=, a.checked_add(b));
                    same!(a, b, -, -=, a.checked_sub(b));
                    same!(a, b, *, *=, a.checked_mul(b));
                    same!(a, b, /, /=, a.checked_div(b));
                    same!(a, b, %, %=, a.checked_rem(b));
                }
                assert_eq!(run(|| -a).ok(), $t::ZERO.checked_sub(a).ok());
                assert_eq!(run(|| -&a).ok(), $t::ZERO.checked_sub(a).ok());
            }
            let xs = [r(1, 2), r(1, 3), r(1, 6)];
            assert_eq!(xs.iter().sum::<$t>(), $t::ONE);
            assert_eq!(xs.into_iter().product::<$t>(), r(1, 36));
            assert_eq!(xs[..0].iter().sum::<$t>(), $t::ZERO);
            assert_eq!(xs[..0].iter().product::<$t>(), $t::ONE);
        })+};
    }
    check!(Rational32 Rational64);
    macro_rules! wide {
        ($($t:ident)+) => {$({
            let (a, b) = (Rational64::new(-2, 3).unwrap(), Rational64::new(5, 4).unwrap());
            let (a, b): ($t, $t) = (a.into(), b.into());
            same!(a, b, +, +=, a.checked_add(b));
            same!(a, b, -, -=, a.checked_sub(b));
            same!(a, b, *, *=, a.checked_mul(b));
            same!(a, b, /, /=, a.checked_div(b));
            same!(a, b, %, %=, a.checked_rem(b));
            same!(a, $t::ZERO, /, /=, a.checked_div($t::ZERO));
            assert_eq!(-(-a), a);
            assert_eq!([a, b].iter().sum::<$t>(), a + b);
        })+};
    }
    wide!(Rational128 Rational256);
}

#[test]
fn enclosures() {
    fn check<T>(text: [&str; 4])
    where
        T: numkit::IntervalEndpoint + numkit::DecimalMean + core::str::FromStr + Debug + PartialEq,
        T::Err: Debug,
    {
        let [a, b, c, d] = text.map(|s| s.parse::<T>().unwrap());
        let (x, y) = (Interval::new(a, b).unwrap(), Interval::new(c, d).unwrap());
        for (x, y) in [(x, y), (y, x)] {
            same!(x, y, +, +=, x.try_add(y));
            same!(x, y, -, -=, x.try_sub(y));
            same!(x, y, *, *=, x.try_mul(y));
            same!(x, y, /, /=, x.try_div(y));
            assert_eq!(-x, x.try_neg().unwrap());
            assert_eq!(-&x, x.try_neg().unwrap());
            assert_eq!([x, y].iter().sum::<Interval<T>>(), x + y);
            assert_eq!([x, y].into_iter().product::<Interval<T>>(), x * y);
            let (p, q) = (
                Ball::try_from_interval(x).unwrap(),
                Ball::try_from_interval(y).unwrap(),
            );
            same!(p, q, +, +=, p.try_add(q));
            same!(p, q, -, -=, p.try_sub(q));
            same!(p, q, *, *=, p.try_mul(q));
            same!(p, q, /, /=, p.try_div(q));
            assert_eq!(
                (-p).try_interval(),
                x.try_neg().and(p.try_interval()).unwrap().try_neg()
            );
            assert_eq!([p, q].iter().sum::<Ball<T>>(), p + q);
        }
        assert!([x; 0].iter().sum::<Interval<T>>().contains_zero());
    }
    check::<Fixed64<2>>(["-1.00", "2.00", "0.50", "3.00"]);
    check::<d64>(["-1.00", "2.00", "0.50", "3.00"]);
    check::<Scaled128>(["-1.00", "2.00", "0.50", "3.00"]);
}

/// Both pair types borrow, assign and accumulate.
#[test]
fn pairs() {
    let z = |a: i64, b: i64| Complex::new(d64::try_from(a).unwrap(), d64::try_from(b).unwrap());
    let (a, b) = (z(3, 4), z(1, -2));
    same!(a, b, +, +=, Ok(z(4, 2)));
    same!(a, b, -, -=, Ok(z(2, 6)));
    same!(a, b, *, *=, Ok(z(11, -2)));
    same!(a, b, /, /=, Ok(a / b));
    assert_eq!(-&a, z(-3, -4));
    assert_eq!([a, b].iter().sum::<Complex<d64>>(), z(4, 2));
    assert_eq!([a, b].into_iter().product::<Complex<d64>>(), z(11, -2));
    assert_eq!([a; 0].iter().product::<Complex<d64>>(), z(1, 0));

    let x = Dual::variable(dec!(3 as d64));
    let y = Dual::constant(dec!(2 as d64));
    same!(x, y, +, +=, Ok(x + y));
    same!(x, y, -, -=, Ok(x - y));
    same!(x, y, *, *=, Ok(x * y));
    same!(x, y, /, /=, Ok(x / y));
    assert_eq!(
        [x, x].iter().product::<Dual<d64>>().derivative,
        dec!(6 as d64)
    );
}

#[test]
fn ordered_keys() {
    let f = |s: &str| s.parse::<Finite<d64>>().unwrap();
    for (a, b) in [
        ("1.00", "3"),
        ("-2.5", "0"),
        ("9e384", "9e384"),
        ("7", "-2"),
    ] {
        let (a, b) = (f(a), f(b));
        same!(a, b, +, +=, a.try_add(&b));
        same!(a, b, -, -=, a.try_sub(&b));
        same!(a, b, *, *=, a.try_mul(&b));
        same!(a, b, /, /=, a.try_div(&b));
        same!(a, b, %, %=, a.try_rem(&b));
        assert_eq!((-a).into_inner(), -a.into_inner());
        // Total admits every result of the underlying type.
        let (x, y) = (Total::new(a.into_inner()), Total::new(b.into_inner()));
        same!(x, y, +, +=, Ok(Total::new(a.into_inner() + b.into_inner())));
        same!(x, y, -, -=, Ok(Total::new(a.into_inner() - b.into_inner())));
        same!(x, y, *, *=, Ok(Total::new(a.into_inner() * b.into_inner())));
        same!(x, y, /, /=, Ok(Total::new(a.into_inner() / b.into_inner())));
        same!(x, y, %, %=, Ok(Total::new(a.into_inner() % b.into_inner())));
    }
    assert_eq!([f("1"), f("2")].iter().sum::<Finite<d64>>(), f("3"));
    let empty: [Finite<d64>; 0] = [];
    assert_eq!(empty.iter().product::<Finite<d64>>(), f("1"));
    assert_eq!(
        [Total::new(d64::ONE); 2]
            .iter()
            .sum::<Total<d64>>()
            .to_string(),
        "2"
    );
}

/// Raw DPD words calculate like the numerical view.
#[test]
fn raw_dpd() {
    let raw = |x: i64| Dpd::<u64>::from_bid(Bid64::try_from(x).unwrap());
    let (a, b) = (raw(7), raw(-2));
    same!(a, b, +, +=, Ok(raw(5)));
    same!(a, b, -, -=, Ok(raw(9)));
    same!(a, b, *, *=, Ok(raw(-14)));
    same!(a, b, /, /=, Ok(Dpd::from(a.numeric() / b.numeric())));
    same!(a, b, %, %=, Ok(raw(1)));
    assert_eq!(-&a, raw(-7));
    assert_eq!([a, b].iter().sum::<Dpd<u64>>(), raw(5));
}

#[test]
fn bit_sets() {
    let (a, b) = (
        Status::INEXACT | Status::ROUNDED,
        Status::ROUNDED | Status::OVERFLOW,
    );
    assert_eq!(a ^ b, Status::INEXACT | Status::OVERFLOW);
    let mut c = a;
    c &= b;
    assert_eq!(c, Status::ROUNDED);
    c ^= a;
    assert_eq!(c, Status::INEXACT);

    let bits = |n: u128| Bits96::try_from(n).unwrap();
    let mask = (1u128 << 96) - 1;
    let (x, y) = (
        0x1234_5678_9abc_def0_0fed_cba9_u128 << 4 & mask,
        mask ^ 0xffff << 40,
    );
    assert_eq!(bits(x) & bits(y), bits(x & y));
    assert_eq!(bits(x) | bits(y), bits(x | y));
    assert_eq!(bits(x) ^ bits(y), bits(x ^ y));
    assert_eq!(!bits(x), bits(!x & mask));
    for n in [0, 1, 31, 95] {
        assert_eq!(bits(x) << n, bits(x << n & mask));
        assert_eq!(bits(x) >> n, bits(x >> n));
    }
    assert!(run(|| bits(x) << 96).is_err());
    assert!(run(|| bits(x) >> 96).is_err());
    let mut z = bits(x);
    z <<= 8;
    z >>= 8;
    z |= bits(1);
    z &= bits(y);
    z ^= bits(2);
    assert_eq!(z, bits(((x << 8 & mask) >> 8 | 1) & y ^ 2));
}

/// The bound that generic code needs is satisfied by every scalar.
#[test]
fn generic_arithmetic() {
    fn total<T>(xs: &[T]) -> T
    where
        T: Clone + ops::Neg<Output = T> + ops::Rem<Output = T> + ops::Div<Output = T>,
        T: for<'a> core::iter::Sum<&'a T> + for<'a> core::iter::Product<&'a T>,
    {
        let (sum, product) = (xs.iter().sum::<T>(), xs.iter().product::<T>());
        -(product % (sum / xs[0].clone()))
    }
    macro_rules! check {
        ($($t:ty),+) => {$(
            let xs = ["2", "3", "5"].map(|s| s.parse::<$t>().unwrap());
            assert_eq!(total(&xs), "0".parse().unwrap(), "{}", stringify!($t));
        )+};
    }
    check!(Fixed32<1>, Fixed256<1>, Numeric<9, 1>, Compact64, Scaled256, DotNetDecimal, d64, Rational32, Rational256);
    #[cfg(feature = "alloc")]
    check!(numkit::Decimal, numkit::Rational);
}

#[cfg(feature = "alloc")]
mod alloc {
    use numkit::{Context, Decimal, DecimalUint, QuadraticSurd, Rational};

    use super::{Ball, Complex, ConversionError, Interval, Status, run};

    #[test]
    fn rationals() {
        let r = |n, d| Rational::new(n, d).unwrap();
        for a in [r(0, 1), r(-7, 3), r(i128::MIN, 5)] {
            for b in [r(0, 1), r(2, 9), r(-1, u128::MAX)] {
                same!(a, b, +, +=, Ok(&a + &b));
                same!(a, b, -, -=, Ok(&a - &b));
                same!(a, b, *, *=, Ok(&a * &b));
                same!(a, b, /, /=, a.checked_div(&b));
                same!(a, b, %, %=, a.checked_rem(&b));
            }
            assert_eq!(-&a, -a.clone());
        }
        // Rational components now divide through the generic operators.
        let z = Complex::new(r(1, 1), r(2, 1));
        assert_eq!(z.clone() / z.clone(), Complex::new(r(1, 1), r(0, 1)));
    }

    #[test]
    fn coefficients() {
        let u = DecimalUint::new;
        let big = &(&u(u128::MAX) * &u(u128::MAX)) + &u(1);
        for (a, b) in [
            (u(17), u(5)),
            (big.clone(), u(9)),
            (u(3), big),
            (u(1), u(0)),
        ] {
            same!(a, b, +, +=, Ok(DecimalUint::add(&a, &b)));
            same!(a, b, -, -=, a.checked_sub(&b).ok_or(ConversionError::Range));
            same!(a, b, *, *=, Ok(DecimalUint::mul(&a, &b)));
            let pair = a.div_rem(&b).ok_or(ConversionError::DivisionByZero);
            same!(a, b, /, /=, pair.clone().map(|x| x.0));
            same!(a, b, %, %=, pair.map(|x| x.1));
        }
        assert_eq!([u(2), u(3)].iter().sum::<DecimalUint>(), u(5));
        assert_eq!([u(2), u(3)].into_iter().product::<DecimalUint>(), u(6));
    }

    #[test]
    fn surds() {
        let root = |n| QuadraticSurd::sqrt(Rational::from_integer(n)).unwrap();
        for (a, b) in [(root(2), root(8)), (root(2), root(3)), (root(2), root(0))] {
            same!(a, b, +, +=, a.checked_add(&b));
            same!(a, b, -, -=, a.checked_sub(&b));
            same!(a, b, *, *=, a.checked_mul(&b));
            same!(a, b, /, /=, a.checked_div(&b));
        }
        assert_eq!(-&root(2), -root(2));
        assert_eq!([root(2), root(2)].iter().sum::<QuadraticSurd>(), root(8));
        assert!(run(|| root(2) + root(3)).unwrap_err().contains("inexact"));
    }

    /// Exact sums and products like `Decimal`, and quotients enclosed at
    /// the default precision.
    #[test]
    fn decimal_enclosures() {
        let d = |s: &str| s.parse::<Decimal>().unwrap();
        let x = Interval::new(d("-1.5"), d("1e30")).unwrap();
        let y = Interval::new(d("2"), d("3.000000000000000000001")).unwrap();
        let mut exact = Context::UNLIMITED;
        same!(x, y, +, +=, x.add_with(&y, &mut exact));
        same!(x, y, -, -=, x.sub_with(&y, &mut exact));
        same!(x, y, *, *=, x.mul_with(&y, &mut exact));
        same!(x, y, /, /=, x.div_with(&y, &mut Context::DEFAULT.clone()));
        assert_eq!(
            (&x + &y).to_string(),
            "[0.5, 1000000000000000000000000000003.000000000000000000001]"
        );
        assert!(run(|| &y / &x).unwrap_err().contains("divide by zero"));
        let one = Interval::singleton(Decimal::ONE).unwrap();
        let three = Interval::singleton(Decimal::from(3)).unwrap();
        assert_eq!(
            (one / three).to_string(),
            "[0.3333333333333333, 0.3333333333333334]"
        );

        let p = Ball::new(d("10"), d("0.5")).unwrap();
        let q = Ball::new(d("4"), d("0")).unwrap();
        assert_eq!((&p + &q).into_parts(), (d("14"), d("0.5")));
        assert_eq!((&p * &q).into_parts(), (d("40"), d("2")));
        assert_eq!((-&p).into_parts(), (d("-10"), d("0.5")));
        same!(p, q, -, -=, p.sub_with(&q, &mut exact));
        same!(p, q, /, /=, p.div_with(&q, &mut Context::DEFAULT.clone()));
    }

    /// Assignments share the scope of the left operand.
    #[test]
    fn expressions() {
        let mut cx = Context::new(3).unwrap();
        let (a, b) = (Decimal::from(2), Decimal::from(7));
        let z = cx
            .eval(|d| {
                let mut x = d(&a);
                x += d(&b);
                x -= &a;
                x *= 3;
                x /= d(&b);
                x %= 2;
                x
            })
            .unwrap();
        assert_eq!(z, Decimal::ONE);
        let mut cx = cx.with_traps(Status::DIVISION_BY_ZERO);
        assert!(
            cx.eval(|d| {
                let mut x = d(&a);
                x /= 0;
                x
            })
            .is_err()
        );
    }
}
