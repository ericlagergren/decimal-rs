//! Time the public destination API, including setup for every fresh batch.
#[cfg(count)]
use std::sync::atomic::Ordering::Relaxed;

use numkit::{Context, Decimal, DecimalBuffer, DecimalUint};

#[cfg(count)]
use super::counter;
use super::{bb, measure, measure_after, next};

// Use the same root generator on both sides to isolate setup cost.
#[allow(dead_code)]
#[path = "../../crates/numkit/src/coeff/ntt.rs"]
mod ntt;

fn setup(n: usize) {
    use ntt::{P, Q, R, table};

    measure(&format!("roots-{n}"), &[n], 8, |length| {
        let mut tables = vec![0; 3 * length];
        let (p, rest) = tables.split_at_mut(length);
        let (q, r) = rest.split_at_mut(length);
        table::<P, 3>(p);
        table::<Q, 19>(q);
        table::<R, 3>(r);
        bb(&tables);
        (
            tables[length - 1],
            tables[2 * length - 1],
            tables[3 * length - 1],
        )
    });
}

fn input(seed: &mut u128, n: usize) -> Decimal {
    let words: Vec<_> = (0..n)
        .map(|_| next(seed) as u64 % (DecimalUint::RADIX - 1) + 1)
        .collect();
    Decimal::from_decimal_limbs(false, &words, 0).unwrap()
}

pub(super) fn run(seed: &mut u128) {
    let mut ctx = Context::UNLIMITED;
    let mut sweep = vec![0u8; 128 << 20];
    // Write one byte per line. A read-only scan could revisit the same zero page.
    let mut cool = || {
        for byte in sweep.iter_mut().step_by(64) {
            *byte = byte.wrapping_add(1);
        }
        bb(&sweep);
    };
    for n in [512usize, 1024, 4096, 8192, 10241] {
        setup((2 * n).next_power_of_two());
        let (a, b) = (input(seed, n), input(seed, n));
        let pair = [(&a, &b)];
        let reps = (4096 / n).max(1);
        let want = ctx.mul(&a, &b);
        for count in [1, 2, 4, 8, 16] {
            measure(
                &format!("batch-{n}-{count}"),
                &pair,
                (reps / count).max(1),
                |(x, y)| {
                    let mut out = DecimalBuffer::default();
                    for _ in 0..count {
                        bb(ctx.mul_into(&mut out, bb(x), bb(y)));
                    }
                    out.into_inner()
                },
            );
        }
        #[cfg(count)]
        let baseline = counter::LIVE.load(Relaxed);
        #[cfg(count)]
        counter::PEAK.store(baseline, Relaxed);
        let mut out = DecimalBuffer::default();
        assert_eq!(ctx.mul_into(&mut out, &a, &b), &want);
        // For fresh fixed-size products the peak in batch-*-1 is
        // exactly what the buffer still owns when the call returns.
        #[cfg(count)]
        assert_eq!(counter::PEAK.load(Relaxed), counter::LIVE.load(Relaxed));
        measure(&format!("warm-{n}"), &pair, reps, |(x, y)| {
            ctx.mul_into(&mut out, x, y);
            out.value().exponent()
        });
        assert_eq!(out.value(), &want);
        measure_after(&format!("cold-{n}"), &pair, 1, &mut cool, |(x, y)| {
            ctx.mul_into(&mut out, x, y);
            out.value().exponent()
        });
        assert_eq!(out.value(), &want);
        drop(out);
        #[cfg(count)]
        assert_eq!(baseline, counter::LIVE.load(Relaxed));
        measure(&format!("plain-{n}"), &pair, reps, |(x, y)| {
            let mut dst = Decimal::ZERO;
            ctx.mul_into(&mut dst, x, y);
            dst
        });
        assert!(ctx.status().is_empty());
    }
    // Grow across a padding cliff, then reuse prefixes for shorter and
    // cyclic transforms. Compare every result outside the timed loop.
    let mixed: Vec<_> = [512, 1024, 1025, 1281, 1024, 1280, 512, 513]
        .map(|n| (input(seed, n), input(seed, n)))
        .into();
    let mut out = DecimalBuffer::default();
    for (x, y) in &mixed {
        let want = ctx.fma(x, y, &Decimal::ONE);
        assert_eq!(ctx.fma_into(&mut out, x, y, &Decimal::ONE), &want);
    }
    measure("mixed-fma", &[mixed.as_slice()], 2, |pairs| {
        for (x, y) in pairs {
            bb(ctx.fma_into(&mut out, x, y, &Decimal::ONE));
        }
        out.value().exponent()
    });
    assert!(ctx.status().is_empty());
}
