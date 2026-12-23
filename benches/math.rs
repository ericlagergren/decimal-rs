//! Small, dependency-free timings for reusable mathematical operations.
use std::{hint::black_box, time::Instant};

use decimal::{
    DecimalPolynomial, DecimalPolynomialRoot, DecimalSpecial, LinearTable, Quadrature, d64,
};

fn run<T>(name: &str, mut f: impl FnMut() -> T) {
    let mut samples = [0u128; 9];
    for t in &mut samples {
        let start = Instant::now();
        for _ in 0..10_000 {
            black_box(f());
        }
        *t = start.elapsed().as_nanos();
    }
    samples.sort_unstable();
    println!("{name}: {:.1} ns/op", samples[4] as f64 / 10_000.0);
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let x = "3.141592653589793".parse::<d64>()?;
    run("d64 terms", || {
        black_box(x).continued_fraction().map(Iterator::count)
    });
    run("d64 convergents", || {
        black_box(x).convergents().map(Iterator::last)
    });
    run("d64 denominator <= 100", || {
        black_box(x).limit_denominator(black_box(100))
    });
    let coefficients = [d64::ONE; 9];
    run("d64 degree 8", || {
        black_box(x).try_polyval(black_box(&coefficients))
    });
    run("d64 degree 8 with derivative", || {
        black_box(x).try_polyval_with_derivative(black_box(&coefficients))
    });
    let quadratic = [d64::ONE, d64::ZERO, "-2".parse()?];
    let two = "2".parse()?;
    run("d64 quadratic root, 12 bisections", || {
        d64::try_polyroot(black_box(&quadratic), d64::ONE, two, 12)
    });
    run("d64 Simpson, 9 samples", || {
        d64::integrate(black_box(&coefficients), x, Quadrature::Simpson)
    });
    let knots = [(d64::ZERO, d64::ONE), (two, x), (x, two)];
    let table = LinearTable::new(&knots)?;
    run("d64 table interpolation", || table.at(black_box(&d64::ONE)));
    let tail = "10".parse::<d64>()?;
    run("d64 erf(1)", || black_box(d64::ONE).try_erf());
    run("d64 erfc(10)", || black_box(tail).try_erfc());
    run("d64 gamma", || black_box(x).try_gamma());
    Ok(())
}
