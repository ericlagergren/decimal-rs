//! Exhaustive arithmetic in tiny contexts against a second implementation.
//!
//! The model below follows the text of the General Decimal Arithmetic
//! specification. It holds every intermediate as an exact fraction and shares
//! no code with the crate. With one or two digits and a handful of exponents,
//! every pairing of the operands below runs in all ten rounding modes, with
//! and without clamping. That reaches each boundary between normal, subnormal,
//! overflowing and folded-down results many times over.
#![cfg(test)]

use numkit::{Context, Decimal, Rounding, Status};

const MODES: [Rounding; 10] = [
    Rounding::Down,
    Rounding::HalfUp,
    Rounding::HalfEven,
    Rounding::Ceiling,
    Rounding::Floor,
    Rounding::HalfDown,
    Rounding::HalfCeiling,
    Rounding::HalfFloor,
    Rounding::Up,
    Rounding::ZeroFiveUp,
];

const INVALID: Status = Status::INVALID_OPERATION;

/// The triad [sign, coefficient, exponent], or a special value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Model {
    Finite(bool, u128, i64),
    Infinite(bool),
    Nan,
}

impl From<&Decimal> for Model {
    fn from(x: &Decimal) -> Self {
        let neg = x.is_sign_negative();
        match x.mantissa() {
            Some(m) => Self::Finite(neg, m, x.exponent()),
            None if x.is_infinite() => Self::Infinite(neg),
            None => Self::Nan,
        }
    }
}

type Answer = (Model, Status);

fn ten(n: i64) -> u128 {
    10u128.pow(n.try_into().unwrap())
}

/// A nonnegative fraction. Exponents stay small enough for exact products.
#[derive(Clone, Copy, Debug)]
struct Ratio(u128, u128);

impl Ratio {
    fn new(n: u128, d: u128, e: i64) -> Self {
        Self(n * ten(e.max(0)), d * ten((-e).max(0)))
    }

    /// The value in units of 10^e, as an integer and a remainder over a divisor.
    fn split(self, e: i64) -> (u128, u128, u128) {
        let Self(n, d) = self;
        let (n, d) = (n * ten((-e).max(0)), d * ten(e.max(0)));
        (n / d, n % d, d)
    }

    /// Exponent of the most significant digit of a nonzero value.
    fn adjusted(self) -> i64 {
        (-24..24).rev().find(|&e| self.split(e).0 != 0).unwrap()
    }
}

#[derive(Clone, Copy, Debug)]
struct Limits {
    p: i64,
    emin: i64,
    emax: i64,
    clamp: bool,
    mode: Rounding,
}

impl Limits {
    fn context(self) -> Context {
        Context::new(self.p as usize)
            .unwrap()
            .with_exponents(self.emin, self.emax)
            .unwrap()
            .with_clamp(self.clamp)
            .with_rounding(self.mode)
    }

    fn etiny(self) -> i64 {
        self.emin - (self.p - 1)
    }

    fn etop(self) -> i64 {
        if self.clamp {
            self.emax - (self.p - 1)
        } else {
            self.emax
        }
    }

    /// Whether the rounding algorithm adds one to the kept digits.
    fn increments(self, neg: bool, kept: u128, twice: u128, whole: u128) -> bool {
        match self.mode {
            Rounding::Down => false,
            Rounding::Up => true,
            Rounding::HalfUp => twice >= whole,
            Rounding::HalfDown => twice > whole,
            Rounding::HalfCeiling => twice > whole || twice == whole && !neg,
            Rounding::HalfFloor => twice > whole || twice == whole && neg,
            Rounding::HalfEven => twice > whole || twice == whole && kept % 2 == 1,
            Rounding::Ceiling => !neg,
            Rounding::Floor => neg,
            Rounding::ZeroFiveUp => kept.is_multiple_of(5),
        }
    }

    fn zero(self, neg: bool, e: i64) -> Answer {
        let bounded = e.max(self.etiny()).min(self.etop());
        let flags = if bounded == e {
            Status::EMPTY
        } else {
            Status::CLAMPED
        };
        (Model::Finite(neg, 0, bounded), flags)
    }

    fn overflow(self, neg: bool) -> Answer {
        let finite = match self.mode {
            Rounding::Down | Rounding::ZeroFiveUp => true,
            Rounding::Ceiling => neg,
            Rounding::Floor => !neg,
            _ => false,
        };
        let z = if finite {
            Model::Finite(neg, ten(self.p) - 1, self.emax - self.p + 1)
        } else {
            Model::Infinite(neg)
        };
        (z, Status::OVERFLOW | Status::INEXACT | Status::ROUNDED)
    }

    /// Arithmetic operation rules. An exact result takes the exponent closest
    /// to the ideal one that the precision and Etiny allow.
    fn finish(self, neg: bool, v: Ratio, ideal: i64) -> Answer {
        if v.0 == 0 {
            return self.zero(neg, ideal);
        }
        let adjusted = v.adjusted();
        let finest = (adjusted - (self.p - 1)).max(self.etiny());
        let mut flags = if adjusted < self.emin {
            Status::SUBNORMAL
        } else {
            Status::EMPTY
        };
        let (mut kept, rest, whole) = v.split(finest);
        let mut e = finest;
        if rest == 0 {
            while e < ideal && kept.is_multiple_of(10) {
                kept /= 10;
                e += 1;
            }
            if ideal < finest {
                flags |= Status::ROUNDED;
            }
        } else {
            flags |= Status::INEXACT | Status::ROUNDED;
            if flags.contains(Status::SUBNORMAL) {
                flags |= Status::UNDERFLOW;
            }
            kept += u128::from(self.increments(neg, kept, rest * 2, whole));
            if kept == ten(self.p) {
                kept /= 10;
                e += 1;
            }
            if kept == 0 {
                return (Model::Finite(neg, 0, e), flags | Status::CLAMPED);
            }
        }
        if kept.ilog10() as i64 + e > self.emax {
            return self.overflow(neg);
        }
        while e > self.etop() {
            kept *= 10;
            e -= 1;
            flags |= Status::CLAMPED;
        }
        (Model::Finite(neg, kept, e), flags)
    }

    /// Add and subtract, on operands that may exceed the precision.
    fn sum(self, x: Triad, y: Triad) -> Answer {
        let e = x.e.min(y.e);
        let signed = |v: Triad| {
            let m = (v.c * ten(v.e - e)) as i128;
            if v.neg { -m } else { m }
        };
        let z = signed(x) + signed(y);
        let neg = if z == 0 {
            x.neg && y.neg || x.neg != y.neg && self.mode == Rounding::Floor
        } else {
            z < 0
        };
        self.finish(neg, Ratio::new(z.unsigned_abs(), 1, e), e)
    }

    /// All positive finite values with their canonical coefficients, least first.
    fn values(self) -> Vec<Ratio> {
        let mut all = vec![];
        for e in self.etiny()..=self.emax - self.p + 1 {
            for c in 1..ten(self.p) {
                if e == self.etiny() || c >= ten(self.p - 1) {
                    all.push(Ratio::new(c, 1, e));
                }
            }
        }
        all
    }

    /// Next-plus for false and next-minus for true, by searching every value.
    fn neighbor(self, x: Triad, down: bool, values: &[Ratio]) -> Model {
        let v = Ratio::new(x.c, 1, x.e);
        let above = |a: &Ratio, b: &Ratio| a.0 * b.1 > b.0 * a.1;
        // Moving away from zero looks upward in magnitude.
        let (neg, found) = if x.c == 0 {
            (down, values.first())
        } else if x.neg == down {
            let Some(z) = values.iter().find(|z| above(z, &v)) else {
                return Model::Infinite(x.neg);
            };
            (x.neg, Some(z))
        } else {
            (x.neg, values.iter().rev().find(|z| above(&v, z)))
        };
        let Some(z) = found else {
            return Model::Finite(neg, 0, self.etiny());
        };
        let e = (z.adjusted() - self.p + 1).max(self.etiny());
        Model::Finite(neg, z.split(e).0, e)
    }
}

#[derive(Clone, Copy, Debug)]
struct Triad {
    neg: bool,
    c: u128,
    e: i64,
}

impl Triad {
    fn decimal(self) -> Decimal {
        Decimal::from_parts(self.neg, self.c.into(), self.e).unwrap()
    }
}

/// Coefficients around ties, carries, trailing zeros and excess digits.
const COEFFICIENTS: [u128; 10] = [0, 1, 2, 5, 7, 9, 10, 15, 95, 99];

fn operands() -> Vec<(Triad, Decimal)> {
    let mut all = vec![];
    for neg in [false, true] {
        for c in COEFFICIENTS {
            for e in -3..=2 {
                let x = Triad { neg, c, e };
                all.push((x, x.decimal()));
            }
        }
    }
    all
}

/// Every mode and clamp setting for one- and two-digit contexts.
fn limits() -> impl Iterator<Item = Limits> {
    let shapes = [(1, -1, 1), (2, -2, 2), (2, -1, 2)];
    shapes.into_iter().flat_map(|(p, emin, emax)| {
        [false, true].into_iter().flat_map(move |clamp| {
            MODES.into_iter().map(move |mode| Limits {
                p,
                emin,
                emax,
                clamp,
                mode,
            })
        })
    })
}

/// Compare the value, the exponent and every condition.
#[track_caller]
fn check(
    l: Limits,
    name: &str,
    args: &[Triad],
    want: Answer,
    f: impl FnOnce(&mut Context) -> Decimal,
) {
    let mut c = l.context();
    let z = f(&mut c);
    assert_eq!((Model::from(&z), c.status()), want, "{name} {args:?} {l:?}");
}

/// Integer quotient and remainder of aligned magnitudes.
fn quotient(x: Triad, y: Triad) -> (u128, u128, u128, i64) {
    let e = x.e.min(y.e);
    let (a, b) = (x.c * ten(x.e - e), y.c * ten(y.e - e));
    (a / b, a % b, b, e)
}

#[test]
fn binary_operations() {
    let all = operands();
    for l in limits() {
        for (x, a) in &all {
            for (y, b) in &all {
                let (x, y) = (*x, *y);
                let args = [x, y];
                let neg = x.neg != y.neg;
                check(l, "add", &args, l.sum(x, y), |c| c.add(a, b));
                let minus = Triad { neg: !y.neg, ..y };
                check(l, "subtract", &args, l.sum(x, minus), |c| c.sub(a, b));
                let product = l.finish(neg, Ratio::new(x.c * y.c, 1, x.e + y.e), x.e + y.e);
                check(l, "multiply", &args, product, |c| c.mul(a, b));

                let nan = |f| (Model::Nan, INVALID | f);
                let (div, int, rem, near) = if y.c == 0 && x.c == 0 {
                    let z = nan(Status::DIVISION_UNDEFINED);
                    (z, z, z, z)
                } else if y.c == 0 {
                    let z = (Model::Infinite(neg), Status::DIVISION_BY_ZERO);
                    (z, z, nan(Status::EMPTY), nan(Status::EMPTY))
                } else {
                    let (q, r, m, e) = quotient(x, y);
                    let impossible = nan(Status::DIVISION_IMPOSSIBLE);
                    let up = r * 2 > m || r * 2 == m && q % 2 == 1;
                    let residue = |neg, r| l.finish(neg, Ratio::new(r, 1, e), e);
                    (
                        l.finish(neg, Ratio::new(x.c, y.c, x.e - y.e), x.e - y.e),
                        if q < ten(l.p) {
                            (Model::Finite(neg, q, 0), Status::EMPTY)
                        } else {
                            impossible
                        },
                        if q < ten(l.p) {
                            residue(x.neg, r)
                        } else {
                            impossible
                        },
                        if q + u128::from(up) < ten(l.p) {
                            residue(x.neg != up, if up { m - r } else { r })
                        } else {
                            impossible
                        },
                    )
                };
                check(l, "divide", &args, div, |c| c.div(a, b));
                check(l, "divide-integer", &args, int, |c| c.div_int(a, b));
                check(l, "remainder", &args, rem, |c| c.rem(a, b));
                check(l, "remainder-near", &args, near, |c| c.rem_near(a, b));
            }
        }
    }
}

/// A single rounding of an exact product plus an addend, including pairs that
/// cancel exactly and pairs that a rounded product would get wrong.
#[test]
fn fused_multiply_add() {
    let all = operands();
    let few = |step: usize| all.iter().step_by(step);
    for l in limits() {
        for (x, a) in few(5) {
            for (y, b) in few(11) {
                let product = Triad {
                    neg: x.neg != y.neg,
                    c: x.c * y.c,
                    e: x.e + y.e,
                };
                for (z, d) in few(7) {
                    let want = l.sum(product, *z);
                    check(l, "fused-multiply-add", &[*x, *y, *z], want, |c| {
                        c.fma(a, b, d)
                    });
                }
            }
        }
    }
}

/// Operands too far apart to align cheaply. The smaller one can still decide
/// a tie, a directed rounding or a borrow from a power of ten.
#[test]
fn distant_operands() {
    let one = Triad {
        neg: false,
        c: 1,
        e: 0,
    };
    for p in 1..=3 {
        for mode in MODES {
            let l = Limits {
                p,
                emin: -16,
                emax: 9,
                clamp: false,
                mode,
            };
            for (m, neg) in [(0, false), (1, false), (1, true)] {
                for c in [
                    0, 1, 5, 9, 10, 15, 25, 95, 99, 100, 105, 995, 1000, 1005, 9995,
                ] {
                    for gap in 1..=12 {
                        for d in [0, 1, 5, 9, 99, 12345] {
                            let x = Triad {
                                neg: m == 0,
                                c,
                                e: 2,
                            };
                            let y = Triad {
                                neg,
                                c: d,
                                e: 2 - gap,
                            };
                            let (a, b) = (x.decimal(), y.decimal());
                            let want = l.sum(x, y);
                            check(l, "add", &[x, y], want, |c| c.add(&a, &b));
                            check(l, "add", &[y, x], want, |c| c.add(&b, &a));
                            check(l, "fused-multiply-add", &[x, one, y], want, |c| {
                                c.fma(&a, &one.decimal(), &b)
                            });
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn quantize_and_scaleb() {
    let all = operands();
    for l in limits() {
        for (x, a) in &all {
            for e in -6..=5 {
                let y = Triad { neg: true, c: 7, e };
                let in_range = e >= l.etiny() && e <= l.emax;
                let (kept, rest, whole) = Ratio::new(x.c, 1, x.e).split(e);
                let up = rest != 0 && l.increments(x.neg, kept, rest * 2, whole);
                let kept = kept + u128::from(up);
                let fits = kept < ten(l.p) && (kept == 0 || kept.ilog10() as i64 + e <= l.emax);
                let want = if !in_range || !fits {
                    (Model::Nan, INVALID)
                } else if x.c == 0 {
                    l.zero(x.neg, e)
                } else {
                    // Rounding happens before the exponent check, so the
                    // result itself is exact and never underflows.
                    let (z, mut f) = if kept == 0 {
                        l.zero(x.neg, e)
                    } else {
                        l.finish(x.neg, Ratio::new(kept, 1, e), e)
                    };
                    if e > x.e {
                        f |= Status::ROUNDED;
                    }
                    if rest != 0 {
                        f |= Status::INEXACT;
                    }
                    (z, f)
                };
                check(l, "quantize", &[*x, y], want, |c| {
                    c.quantize_like(a, &y.decimal())
                });
            }
            for n in -10i64..=10 {
                let want = if n.abs() <= 2 * (l.emax + l.p) {
                    l.finish(x.neg, Ratio::new(x.c, 1, x.e + n), x.e + n)
                } else {
                    (Model::Nan, INVALID)
                };
                let y = Triad {
                    neg: n < 0,
                    c: n.unsigned_abs().into(),
                    e: 0,
                };
                check(l, "scaleb", &[*x, y], want, |c| {
                    c.scaleb(a, &Decimal::from(n))
                });
            }
        }
    }
}

#[test]
fn unary_operations() {
    let all = operands();
    for l in limits() {
        let values = l.values();
        for (x, a) in &all {
            let x = *x;
            let args = [x];
            let zero = Triad {
                neg: false,
                c: 0,
                e: x.e,
            };
            let minus = Triad { neg: !x.neg, ..x };
            check(l, "plus", &args, l.sum(zero, x), |c| c.plus(a));
            check(l, "minus", &args, l.sum(zero, minus), |c| c.minus(a));
            let abs = l.sum(zero, if x.neg { minus } else { x });
            check(l, "abs", &args, abs, |c| c.abs(a));

            // Reduce rounds as plus, keeps the sign and strips every zero
            // that the largest stored exponent permits.
            let (z, f) = l.finish(x.neg, Ratio::new(x.c, 1, x.e), x.e);
            let reduced = match z {
                Model::Finite(neg, 0, _) => Model::Finite(neg, 0, 0),
                Model::Finite(neg, mut c, mut e) => {
                    while c.is_multiple_of(10) && e < l.etop() {
                        c /= 10;
                        e += 1;
                    }
                    Model::Finite(neg, c, e)
                }
                z => z,
            };
            check(l, "reduce", &args, (reduced, f), |c| c.reduce(a));

            // Integral rounding ignores the precision and exponent bounds.
            let (kept, rest, whole) = Ratio::new(x.c, 1, x.e).split(0);
            let up = rest != 0 && l.increments(x.neg, kept, rest * 2, whole);
            let integer = if x.e >= 0 {
                Model::Finite(x.neg, x.c, x.e)
            } else {
                Model::Finite(x.neg, kept + u128::from(up), 0)
            };
            let flags = if x.e >= 0 || x.c == 0 {
                Status::EMPTY
            } else if rest == 0 {
                Status::ROUNDED
            } else {
                Status::ROUNDED | Status::INEXACT
            };
            let name = "round-to-integral-exact";
            check(l, name, &args, (integer, flags), |c| c.round_to_int(a));
            let name = "round-to-integral-value";
            check(l, name, &args, (integer, Status::EMPTY), |c| {
                c.integral_value(a)
            });

            let next = l.neighbor(x, false, &values);
            check(l, "next-plus", &args, (next, Status::EMPTY), |c| {
                c.next_plus(a)
            });
            let next = l.neighbor(x, true, &values);
            check(l, "next-minus", &args, (next, Status::EMPTY), |c| {
                c.next_minus(a)
            });

            let logb = if x.c == 0 {
                (Model::Infinite(true), Status::DIVISION_BY_ZERO)
            } else {
                let e = x.e + x.c.ilog10() as i64;
                l.finish(e < 0, Ratio::new(e.unsigned_abs().into(), 1, 0), 0)
            };
            check(l, "logb", &args, logb, |c| c.logb(a));
            check(l, "square-root", &args, root(l, x), |c| c.sqrt(a));
        }
    }
}

/// Square root by searching for the largest coefficient whose square fits.
/// The rounding mode is always half-even.
fn root(l: Limits, x: Triad) -> Answer {
    let ideal = x.e.div_euclid(2);
    let l = Limits {
        mode: Rounding::HalfEven,
        ..l
    };
    if x.c == 0 {
        return l.zero(x.neg, ideal);
    }
    if x.neg {
        return (Model::Nan, INVALID);
    }
    let v = Ratio::new(x.c, 1, x.e);
    // Four extra places decide every rounding: a root with more digits than
    // this is irrational, so add a sticky unit below the last place.
    let e = ideal - 6;
    let square = v.split(2 * e).0;
    let k = square.isqrt();
    let exact = k * k == square;
    l.finish(
        false,
        Ratio::new(k * 10 + u128::from(!exact), 1, e - 1),
        ideal,
    )
}

#[test]
fn comparisons() {
    let all = operands();
    let l = Limits {
        p: 1,
        emin: -1,
        emax: 1,
        clamp: false,
        mode: Rounding::HalfEven,
    };
    for (x, a) in &all {
        for (y, b) in &all {
            let e = x.e.min(y.e);
            let signed = |v: &Triad| {
                let m = (v.c * ten(v.e - e)) as i128;
                if v.neg { -m } else { m }
            };
            let order = signed(x).cmp(&signed(y));
            let args = [*x, *y];
            let bit = |n: i8| {
                (
                    Model::Finite(n < 0, n.unsigned_abs().into(), 0),
                    Status::EMPTY,
                )
            };
            check(l, "compare", &args, bit(order as i8), |c| c.compare(a, b));
            check(l, "compare-signal", &args, bit(order as i8), |c| {
                c.compare_signal(a, b)
            });

            // Compare-total: by sign, then value, then exponent, with the
            // last two reversed below zero.
            let magnitude = |v: &Triad| v.c * ten(v.e - e);
            let rank = |v: &Triad, w: &Triad| magnitude(v).cmp(&magnitude(w)).then(v.e.cmp(&w.e));
            let total = y.neg.cmp(&x.neg).then(if x.neg {
                rank(x, y).reverse()
            } else {
                rank(x, y)
            });
            assert_eq!(a.total_cmp(b), total, "{x:?} {y:?}");
            assert_eq!(a.total_cmp_abs(b), rank(x, y), "{x:?} {y:?}");
            assert_eq!(a.same_quantum(b), x.e == y.e);

            // Equal operands choose by sign and exponent, which is the total
            // order. Magnitudes come first for the other two operations.
            let by_magnitude = magnitude(x).cmp(&magnitude(y)).then(order).then(total);
            let by_value = order.then(total);
            let deliver = |v: &Triad| l.finish(v.neg, Ratio::new(v.c, 1, v.e), v.e);
            let larger = |o: std::cmp::Ordering| deliver(if o.is_ge() { x } else { y });
            let smaller = |o: std::cmp::Ordering| deliver(if o.is_le() { x } else { y });
            check(l, "max", &args, larger(by_value), |c| c.max(a, b));
            check(l, "min", &args, smaller(by_value), |c| c.min(a, b));
            check(l, "max-magnitude", &args, larger(by_magnitude), |c| {
                c.max_mag(a, b)
            });
            check(l, "min-magnitude", &args, smaller(by_magnitude), |c| {
                c.min_mag(a, b)
            });
        }
    }
}

/// Next-toward raises the flags of adding or subtracting an infinitesimal.
#[test]
fn next_toward() {
    let all = operands();
    for l in limits() {
        let values = l.values();
        for (x, a) in &all {
            for (y, b) in all.iter().step_by(3) {
                let order = a.partial_cmp(b).unwrap();
                let want = if order.is_eq() {
                    (Model::Finite(y.neg, x.c, x.e), Status::EMPTY)
                } else {
                    let z = l.neighbor(*x, order.is_gt(), &values);
                    let lost = Status::INEXACT | Status::ROUNDED;
                    let flags = match z {
                        Model::Infinite(_) => lost | Status::OVERFLOW,
                        Model::Finite(_, 0, _) => {
                            lost | Status::UNDERFLOW | Status::SUBNORMAL | Status::CLAMPED
                        }
                        Model::Finite(_, c, e) if c.ilog10() as i64 + e < l.emin => {
                            lost | Status::UNDERFLOW | Status::SUBNORMAL
                        }
                        _ => Status::EMPTY,
                    };
                    (z, flags)
                };
                check(l, "next-toward", &[*x, *y], want, |c| c.next_toward(a, b));
            }
        }
    }
}

/// Digit strings make the definitions of these operations direct.
#[test]
fn digit_operations() {
    let digits = |x: u128, p: usize| {
        let s = format!("{x:0>p$}");
        s[s.len() - p..].to_string()
    };
    for p in 1..=3 {
        let l = Limits {
            p: p as i64,
            emin: -3,
            emax: 3,
            clamp: false,
            mode: Rounding::Down,
        };
        for c in 0..1300u128 {
            let x = Triad {
                neg: c % 2 == 1,
                c,
                e: 1,
            };
            let s = digits(c, p);
            for n in -4i64..=4 {
                let y = Decimal::from(n);
                let k = n.unsigned_abs() as usize;
                let (shift, rotate) = if k > p {
                    ((Model::Nan, INVALID), (Model::Nan, INVALID))
                } else {
                    let zeros = "0".repeat(k);
                    let (shifted, at) = if n < 0 {
                        (format!("{zeros}{}", &s[..p - k]), p - k)
                    } else {
                        (format!("{}{zeros}", &s[k..]), k)
                    };
                    let rotated = format!("{}{}", &s[at..], &s[..at]);
                    let model =
                        |s: String| (Model::Finite(x.neg, s.parse().unwrap(), x.e), Status::EMPTY);
                    (model(shifted), model(rotated))
                };
                let a = x.decimal();
                check(l, "shift", &[x], shift, |c| c.shift(&a, &y));
                check(l, "rotate", &[x], rotate, |c| c.rotate(&a, &y));
            }
        }
        // Every pair of logical operands up to one digit past the precision.
        let logical = |n: u32| format!("{n:b}").parse::<u128>().unwrap();
        for a in 0..16 {
            for b in 0..16 {
                let (x, y) = (Decimal::from(logical(a)), Decimal::from(logical(b)));
                let mask = (1 << p) - 1;
                let want = |n: u32| (Model::Finite(false, logical(n & mask), 0), Status::EMPTY);
                check(l, "and", &[], want(a & b), |c| c.and(&x, &y));
                check(l, "or", &[], want(a | b), |c| c.or(&x, &y));
                check(l, "xor", &[], want(a ^ b), |c| c.xor(&x, &y));
                check(l, "invert", &[], want(!a), |c| c.invert(&x));
            }
        }
    }
}
