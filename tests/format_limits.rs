//! Constants at the exponent limits of the formats, and exact reductions of
//! the least and the greatest numbers.

use decimal::{
    Bid32, Bid64, Bid96, Bid128, Dpd32, Dpd64, Dpd96, Dpd128, ExactDot, ExactSum, Rounding, Status,
};

#[test]
fn limits() {
    macro_rules! check {
        ($($t:ident)+) => {$({
            let digits = $t::DIGITS as i64;
            let parse = |s: String| $t::parse_exact(&s).unwrap();
            let same = |x: $t, y: $t| assert_eq!(x.to_bits(), y.to_bits(), "{x:?} {y:?}");
            let (etiny, etop) = ($t::EMIN + 1 - digits, $t::EMAX + 1 - digits);
            let nines = "9".repeat($t::DIGITS);
            let least = $t::MIN_POSITIVE_SUBNORMAL;
            same(least, parse(format!("1e{etiny}")));
            let zeros = "0".repeat($t::DIGITS - 1);
            same($t::MIN_POSITIVE, parse(format!("1{zeros}e{etiny}")));
            same($t::MAX, parse(format!("{nines}e{etop}")));
            same($t::MIN, parse(format!("-{nines}e{etop}")));

            let mut sum = ExactSum::<$t>::new();
            for x in [least, $t::MAX, least, least, $t::MIN] {
                sum.push(x).unwrap();
            }
            let (z, flags) = sum.finish_round(Rounding::HalfEven);
            same(z, parse(format!("3e{etiny}")));
            assert_eq!(flags, Status::SUBNORMAL);
            let (z, flags) = sum.mean_round(Rounding::Up).unwrap();
            same(z, least);
            assert!(flags.contains(Status::UNDERFLOW | Status::INEXACT));

            // The products are 10^(2 etiny) and nearly 10^(2 (EMAX + 1)).
            let mut dot = ExactDot::<$t>::new();
            for (x, y) in [(least, least), ($t::MAX, $t::MAX), ($t::MAX, $t::MIN)] {
                dot.add_product(x, y).unwrap();
            }
            let (z, flags) = dot.finish_round(Rounding::Up);
            same(z, least);
            assert!(flags.contains(Status::UNDERFLOW | Status::INEXACT));
        })+};
    }
    check!(Bid32 Dpd32 Bid64 Dpd64 Bid96 Dpd96 Bid128 Dpd128);
}
