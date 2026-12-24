//! Operators in a context must keep local rounding and report traps once.

#![cfg(feature = "alloc")]

use decimal::{Context, Decimal, EvalError, Fixed64, Rounding, Status};

#[test]
fn deferred_traps_are_local() {
    let mut cx = Context::DECIMAL32;
    let one = Decimal::ONE;
    cx.raise(Status::OVERFLOW);
    assert_eq!(cx.eval(|d| d(&one) + 2), Ok(Decimal::from(3)));
    for _ in 0..2 {
        let result = cx.eval(|d| d(&one) / 0 - d(&one) / 0);
        assert_eq!(
            result,
            Err(Status::DIVISION_BY_ZERO | Status::INVALID_OPERATION)
        );
    }
    assert_eq!(
        cx.clear_status(),
        Status::OVERFLOW | Status::DIVISION_BY_ZERO | Status::INVALID_OPERATION
    );
    assert_eq!(cx.check(), Ok(()));
}

#[test]
fn operators_use_context_rounding() {
    let mut cx = Context::new(3).unwrap().with_rounding(Rounding::Down);
    let one = Decimal::ONE;
    let z = cx.eval(|d| d(&one) / 3 * 3).unwrap();
    assert_eq!(z, Decimal::new(999, 3));
    assert_eq!(cx.status(), Status::INEXACT | Status::ROUNDED);
    cx.traps = Status::INEXACT;
    assert_eq!(cx.eval(|d| d(&one) / 3), Err(Status::INEXACT));
    assert_eq!(cx.eval(|d| -(d(&one) * 7 % 3)), Ok(-one.clone()));
}

#[test]
fn price_and_fused_calculation() {
    let mut cx = Context::new(50)
        .unwrap()
        .with_rounding(Rounding::HalfUp)
        .with_traps(!(Status::INEXACT | Status::ROUNDED));
    let par = Decimal::from(100);
    let rate = Fixed64::<2>::from_raw(425);
    let price = cx
        .eval(|d| (d(&par) - d(&rate) * 91 / 360).quantize(6))
        .unwrap();
    assert_eq!(price.to_string(), "98.925694");
    assert_eq!(cx.status(), Status::INEXACT | Status::ROUNDED);
    let mut cx = Context::DECIMAL32;
    let a = Decimal::new(10001, 2);
    let b = Decimal::new(9999, 4);
    let c = -par;
    let result = cx.eval(|d| -d(&a).mul_add(&d(&b), &d(&c)));
    assert_eq!(result, Ok(Decimal::new(1, 6)));
    assert_eq!(cx.status(), Status::EMPTY);
    assert_eq!(cx.eval(|d| d(&a) * &b + &c), Ok(Decimal::ZERO));
}

#[test]
fn checked_block() {
    let mut cx = Context::new(3).unwrap().with_traps(Status::INEXACT);
    let result = cx.checked(|child| {
        child.traps = Status::EMPTY;
        child.div(&Decimal::ONE, &Decimal::from(3))
    });
    assert_eq!(result, Err(Status::INEXACT));
    assert_eq!(cx.checked(|_| 42), Ok(42));
    assert_eq!(cx.check(), Err(Status::INEXACT));
}

#[test]
fn bound_operators_round_each_step_and_keep_local_flags() {
    let cx = Context::new(2).unwrap().with_rounding(Rounding::HalfUp);
    let one = cx.bind(1);
    let eight = cx.bind(8);
    let mut result = &one / &eight;
    result *= cx.bind(2);
    assert_eq!(result.status(), Status::INEXACT | Status::ROUNDED);
    assert_eq!(result.finish(), Ok(Decimal::new(26, 2)));
    assert_eq!(cx.status(), Status::EMPTY);

    // Binding is exact. Rounding an input early would lose the difference.
    assert_eq!((cx.bind(101) - cx.bind(100)).finish(), Ok(Decimal::ONE));
    let mut x = &eight + cx.bind(2);
    x -= &one;
    x %= cx.bind(5);
    x /= &one;
    x += &eight;
    assert_eq!((-x).finish(), Ok(Decimal::from(-12)));
    assert_eq!((-&cx.bind(125)).finish(), Ok(Decimal::from(-130)));
}

#[test]
fn bound_traps_skip_dependent_operations() {
    let mut cx = Context::new(2)
        .unwrap()
        .with_traps(Status::DIVISION_BY_ZERO | Status::INEXACT);
    cx.raise(Status::INEXACT);
    let one = cx.bind(1);
    let zero = cx.bind(0);
    let failed = &one / &zero;
    let error = Err(EvalError::Trapped(Status::DIVISION_BY_ZERO));

    // Multiplying infinity by zero would also raise INVALID_OPERATION.
    for z in [&failed * &zero, &zero * &failed, -&failed] {
        assert_eq!(z.status(), Status::DIVISION_BY_ZERO);
        assert_eq!(z.finish(), error);
    }

    // Rust evaluates both branches. Keep all flags but propagate the left error.
    let inexact = &one / cx.bind(8);
    let combined = &failed + &inexact;
    assert_eq!(
        combined.status(),
        Status::DIVISION_BY_ZERO | Status::INEXACT | Status::ROUNDED
    );
    assert_eq!(combined.finish(), error);
    assert_eq!(
        (inexact + failed).finish(),
        Err(EvalError::Trapped(Status::INEXACT))
    );
    assert_eq!((&one * &one).finish(), Ok(Decimal::ONE));
    assert_eq!(cx.status(), Status::INEXACT);
}

#[test]
fn bound_operands_require_the_same_instance() {
    let a = Context::default();
    let b = a;
    let mut x = a.bind(1) + b.bind(2);
    x /= a.bind(0);
    assert_eq!(x.status(), Status::EMPTY);
    assert_eq!(x.finish(), Err(EvalError::MixedContexts));
}

#[test]
fn eval_with_binds_tuples_and_arrays_in_one_scope() {
    let mut cx = Context::new(2).unwrap().with_traps(Status::INEXACT);
    let one = Decimal::ONE;
    let eight = Fixed64::<2>::from_raw(800);
    let result = cx.eval_with((&one, &eight), |(a, b)| a / b);
    assert_eq!(result, Err(Status::INEXACT));
    assert_eq!(cx.status(), Status::INEXACT | Status::ROUNDED);
    assert_eq!(cx.eval_with((&one,), |(x,)| x), Ok(Decimal::ONE));
    let result = cx.eval_with([&one; 13], |[a, b, c, ..]| (a + b) * c);
    assert_eq!(result, Ok(Decimal::from(2)));
    assert_eq!(cx.status(), Status::INEXACT | Status::ROUNDED);
}
