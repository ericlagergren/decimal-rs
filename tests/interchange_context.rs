//! Verify per-operation forwarding and scoped conditions.

use decimal::{Bid32, Bid64, Bid128, Dpd32, Dpd64, Dpd128, InterchangeContext, Rounding, Status};

#[test]
fn nested_and_repeated() {
    let mut cx = InterchangeContext::default();
    cx.traps = Status::INEXACT;
    let three = Bid64::try_from(3).unwrap();
    let first = cx.div(Bid64::ONE, three);
    let f = Status::INEXACT | Status::ROUNDED;
    let (second, again) = cx.scope(|c| {
        assert_eq!(c.check(), Ok(()));
        assert_eq!(c.traps, Status::INEXACT);
        c.rounding = Rounding::Ceiling;
        c.traps = Status::EMPTY;
        let (v, inner) = c.scope(|c| c.div(Bid64::ONE, three));
        assert_eq!(inner, f);
        v
    });
    assert!(second > first);
    assert_eq!(again, f);
    assert_eq!(cx.rounding, Rounding::HalfEven);
    assert_eq!(cx.check(), Err(Status::INEXACT));
    assert_eq!(cx.scope(|c| c.add(Bid64::ONE, Bid64::ONE)).1, Status::EMPTY);
    assert_eq!(cx.clear_status(), f);
    assert!(cx.check().is_ok());
}

#[test]
fn same_as_stateless() {
    macro_rules! check {
        ($ty:ty) => {{
            let x = <$ty>::ONE;
            let y = <$ty>::try_from(3).unwrap();
            for r in [Rounding::Floor, Rounding::Up, Rounding::HalfEven] {
                let mut c = InterchangeContext::new(r);
                macro_rules! pair {
                    ($a:expr,$b:expr) => {{
                        let (z, f) = $b;
                        assert_eq!(($a.to_bits(), c.clear_status()), (z.to_bits(), f));
                    }};
                }
                pair!(c.add(x, y), x.add_round(y, r));
                pair!(c.sub(x, x), x.sub_round(x, r));
                pair!(c.mul(x, y), x.mul_round(y, r));
                pair!(c.div(x, y), x.div_round(y, r));
                pair!(c.rem(x, <$ty>::ZERO), x.rem_round(<$ty>::ZERO, r));
                pair!(c.sqrt(y), y.sqrt_round(r));
                pair!(c.fma(x, y, -x), x.mul_add_round(y, -x, r));
                pair!(c.scaleb(x, 7000), x.scaleb_round(7000, r));
                pair!(c.quantize(y, -1), y.quantize_round(-1, r));
                pair!(c.round_to_int(x), x.round_to_int(r));
            }
        }};
    }
    check!(Bid32);
    check!(Dpd32);
    check!(Bid64);
    check!(Dpd64);
    check!(Bid128);
    check!(Dpd128);
}
