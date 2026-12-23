//! Fit a clock offset and drift to a batch of paired timestamps, keeping nanoseconds intact.
mod common;

use common::Result;
use decimal::{Context, Decimal, Fixed128, Status};

const SAMPLE: &str = include_str!("data/pulses.txt");
type Seconds = Fixed128<9>;

fn main() -> Result<()> {
    common::run(SAMPLE, report)
}

struct Pulse {
    line: usize,
    elapsed: Decimal,
    offset: Decimal,
}

fn pulses(input: &str, exact: &mut Context) -> Result<Vec<Pulse>> {
    let mut samples = Vec::new();
    let mut origin = None;
    let mut previous = None;
    for (line, row) in common::rows(input) {
        let mut fields = row.split_whitespace();
        let (Some(reference), Some(device), None) = (fields.next(), fields.next(), fields.next())
        else {
            return Err(format!("line {line}: expected reference and device timestamps").into());
        };
        let parse = |field: &str| {
            field
                .parse::<Seconds>()
                .map_err(|e| format!("line {line}: {e}"))
        };
        let reference = parse(reference)?;
        let device = parse(device)?;
        if previous.is_some_and(|(r, d)| reference <= r || device <= d) {
            return Err(format!("line {line}: both clocks must advance").into());
        }
        previous = Some((reference, device));

        // Convert to arbitrary-precision integer nanoseconds before subtracting.
        let t = Decimal::from(reference.raw());
        let start = origin.get_or_insert_with(|| t.clone());
        samples.push(Pulse {
            line,
            elapsed: exact.sub(&t, start),
            offset: exact.sub(&Decimal::from(device.raw()), &t),
        });
    }
    if samples.len() < 3 {
        return Err("need at least three pulses to measure residuals".into());
    }
    Ok(samples)
}

// Keep the least-squares coefficients over one common denominator.
// This avoids rounding the slope before multiplying it by a long time span.
struct Fit {
    intercept: Decimal,
    slope: Decimal,
    denominator: Decimal,
}

fn fit(samples: &[Pulse], exact: &mut Context) -> Fit {
    let n = Decimal::from(samples.len());
    let (mut sx, mut sy) = (Decimal::ZERO, Decimal::ZERO);
    let (mut sxx, mut sxy) = (Decimal::ZERO, Decimal::ZERO);
    for pulse in samples {
        let (x, y) = (&pulse.elapsed, &pulse.offset);
        sx = exact.add(&sx, x);
        sy = exact.add(&sy, y);
        sxx = exact.fma(x, x, &sxx);
        sxy = exact.fma(x, y, &sxy);
    }

    // For y = a + b*x, solve n*a + sx*b = sy and sx*a + sxx*b = sxy.
    let mut det = |a: &Decimal, b: &Decimal, c: &Decimal, d: &Decimal| {
        let bc = exact.mul(b, c);
        exact.fma(a, d, &-bc)
    };
    Fit {
        intercept: det(&sy, &sx, &sxy, &sxx),
        slope: det(&n, &sy, &sx, &sxy),
        denominator: det(&n, &sx, &sx, &sxx),
    }
}

fn report(input: &str) -> Result<String> {
    let mut exact = Context::UNLIMITED;
    exact.traps = Status::ALL;
    let samples = pulses(input, &mut exact)?;
    let model = fit(&samples, &mut exact);
    let mut squares = Decimal::ZERO;
    let mut worst = Decimal::ZERO;
    let mut worst_line = None;
    for pulse in &samples {
        let predicted = exact.fma(&model.slope, &pulse.elapsed, &model.intercept);
        let residual = exact.fma(&pulse.offset, &model.denominator, &-predicted);
        squares = exact.fma(&residual, &residual, &squares);
        if worst_line.is_none() || residual.abs() > worst.abs() {
            worst = residual;
            worst_line = Some(pulse.line);
        }
    }
    exact.check()?;

    // Only the final divisions and square root need a rounding policy.
    let mut ctx = Context::new(96)?;
    ctx.traps = !(Status::INEXACT | Status::ROUNDED);
    let d = &model.denominator;
    let offset = ctx.div(&model.intercept, d);
    let ppm = ctx.mul(&model.slope, &Decimal::from(1_000_000));
    let drift = ctx.div(&ppm, d);
    let mean_square = ctx.div(&squares, &Decimal::from(samples.len()));
    let root = ctx.sqrt(&mean_square);
    let rms = ctx.div(&root, d);
    let peak = ctx.div(&worst, d);
    let offset = ctx.quantize(&offset, 3);
    let drift = ctx.quantize(&drift, 6);
    let rms = ctx.quantize(&rms, 3);
    let peak = ctx.quantize(&peak, 3);
    ctx.check()?;

    let count = samples.len();
    let line = worst_line.ok_or("no pulses")?;
    Ok(format!(
        "samples\toffset_ns\tdrift_ppm\trms_ns\tworst_ns\tworst_line\n\
         {count}\t{offset}\t{drift}\t{rms}\t{peak}\t{line}\n"
    ))
}

#[cfg(test)]
mod tests {
    use super::{Result, SAMPLE, report};

    #[test]
    fn noisy_clock() -> Result<()> {
        assert_eq!(report(SAMPLE)?, include_str!("data/drift.tsv"));
        Ok(())
    }

    #[test]
    fn one_nanosecond_offset_survives_large_epochs() -> Result<()> {
        let epoch = "1750000000.000000000 1750000000.000000001
                     1750000000.000000001 1750000000.000000002
                     1750000000.000000002 1750000000.000000003";
        let origin = "0 1e-9\n1e-9 2e-9\n2e-9 3e-9";
        let output = report(epoch)?;
        assert_eq!(output, report(origin)?);
        assert!(output.ends_with("3\t1.000\t0.000000\t0.000\t0.000\t1\n"));
        Ok(())
    }

    #[test]
    fn slow_clock_and_long_baseline() -> Result<()> {
        // A one ppm loss across a billion seconds. The sum of squared
        // nanosecond residual numerators in a noisy fit can exceed u128.
        let data = "0 0\n500000000 499999500.000000003\n1000000000 999999000";
        assert!(report(data)?.ends_with("3\t1.000\t-1.000000\t1.414\t2.000\t2\n"));
        Ok(())
    }

    #[test]
    fn reject_invalid_pairs() {
        for input in [
            "1 1\n2 2",
            "0 0\n1 1\n1 2",
            "0 0\n1 1\n2 0",
            "0 0\n1 NaN\n2 2",
            "0 0\n1 1.0000000001\n2 2",
            "0 0\n1 1 2\n2 2",
        ] {
            assert!(report(input).is_err(), "{input}");
        }
    }
}
