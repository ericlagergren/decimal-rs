//! Median of nine batches of identical inputs, with one warmup.
use core::hint::black_box;
use std::time::Instant;

#[allow(
    dead_code,
    reason = "only the public benchmark inputs need the word kernel"
)]
#[path = "../src/cancel.rs"]
mod kernel;

fn measure<T>(name: &str, mut op: impl FnMut() -> T) {
    let mut times = [0.0; 9];
    let batch = || {
        let start = Instant::now();
        for _ in 0..10_000 {
            black_box(op());
        }
        start.elapsed().as_secs_f64() * 1e5
    };
    let mut batch = batch;
    batch();
    for time in &mut times {
        *time = batch();
    }
    times.sort_by(f64::total_cmp);
    println!("{name}: {:.2} ns/op", times[4]);
}

fn main() -> Result<(), decimal::ConversionError> {
    let a = decimal::Rational64::new(71, 84)?;
    let b = decimal::Rational64::new(35, 132)?;
    measure("64/add", || black_box(a).checked_add(black_box(b)));
    measure("64/mul", || black_box(a).checked_mul(black_box(b)));
    measure("64/div", || black_box(a).checked_div(black_box(b)));
    let x = decimal::Rational128::new(i128::MAX, u128::MAX)?;
    measure("128/div", || black_box(x).checked_div(black_box(x)));
    measure("cancel/terminal", || {
        kernel::cancel(black_box(117), black_box(91))
    });
    measure("cancel/word", || {
        kernel::cancel(black_box(123456789), black_box(987654321))
    });
    measure("cancel/mixed-16", || {
        kernel::cancel(black_box(u128::MAX - 2), black_box(61441))
    });
    measure("cancel/mixed-64", || {
        kernel::cancel(black_box(u128::MAX - 2), black_box(u64::MAX as u128 - 18))
    });
    measure("cancel/full", || {
        kernel::cancel(black_box(u128::MAX), black_box((1 << 123) - 1))
    });
    measure("exact/power", || {
        kernel::exact(black_box(27 << 112), black_box(1 << 112))
    });
    measure("exact/word", || {
        kernel::exact(black_box(37 * 1000000007), black_box(37))
    });
    let c = decimal::Rational32::new(12345, 6789)?;
    measure("32/mul", || black_box(c).checked_mul(black_box(c)));
    let w = decimal::Rational256::new(decimal::Fixed256::MAX, [u64::MAX; 4])?;
    measure("256/div", || black_box(w).checked_div(black_box(w)));
    #[cfg(feature = "alloc")]
    {
        use decimal::{BigInt, BigUint, Rational};
        let x = Rational::from_ratio(
            ((BigUint::from(1u8) << 256usize) - 189u8).into(),
            (BigUint::from(1u8) << 256usize) - 357u16,
        )?;
        let y = Rational::from_ratio(
            ((BigUint::from(1u8) << 254usize) + 83u8).into(),
            (BigUint::from(1u8) << 255usize) + 97u8,
        )?;
        measure("arbitrary/four-word-add", || black_box(&x) + black_box(&y));
        measure("arbitrary/four-word-sub", || black_box(&x) - black_box(&y));
        let factor = BigUint::from(3u8 * 5 * 7);
        let u = Rational::from_ratio(
            1u8.into(),
            ((BigUint::from(1u8) << 240usize) + 1u8) * &factor,
        )?;
        let v = Rational::from_ratio(
            1u8.into(),
            ((BigUint::from(1u8) << 241usize) + 1u8) * factor,
        )?;
        measure("arbitrary/four-word-factor-add", || {
            black_box(&u) + black_box(&v)
        });
        measure("arbitrary/four-word-factor-sub", || {
            black_box(&u) - black_box(&v)
        });
        let wide = Rational::from_ratio(BigInt::from(1u8) << 200usize, 3u8.into())?;
        let narrow = Rational::new(-7, 13)?;
        measure("arbitrary/mixed-inline-add", || {
            black_box(&wide) + black_box(&narrow)
        });
        measure("arbitrary/mixed-inline-mul", || {
            black_box(&wide) * black_box(&narrow)
        });
        let high = Rational::new(i128::MAX, u128::MAX)?;
        let low = Rational::new(i128::MIN, u128::MAX - 2)?;
        measure("arbitrary/two-word-add", || {
            black_box(&high) + black_box(&low)
        });
        measure("arbitrary/two-word-mul", || {
            black_box(&high) * black_box(&low)
        });
        let small = Rational::new(65521, 65519)?;
        let other = Rational::new(-65497, 65479)?;
        measure("arbitrary/word-add", || {
            black_box(&small) + black_box(&other)
        });
        measure("arbitrary/word-mul", || {
            black_box(&small) * black_box(&other)
        });
        for bits in [1856usize, 1857, 2048, 2049, 3712, 3713, 3840, 4096, 4097] {
            let num = BigUint::from(1u8) << bits;
            let a = Rational::from_ratio(BigInt::from(&num - &num / 7919u32), 1u8.into())?;
            let b = Rational::from_ratio(BigInt::from(&num - &num / 7907u32), 1u8.into())?;
            measure(&format!("{bits}/integer-product"), || {
                black_box(&a) * black_box(&b)
            });
        }
        for bits in [
            60usize, 64, 65, 120, 128, 129, 960, 961, 992, 993, 1024, 1025, 1920, 1921, 2048, 2049,
            4096,
        ] {
            let d = (BigUint::from(1u8) << bits) - 1u8;
            let a = Rational::from_ratio(BigInt::from(&d - 1u8), d.clone())?;
            let b = Rational::from_ratio(BigInt::from(&d - 2u8), d)?;
            measure(&format!("{bits}/common-product"), || {
                black_box(&a) * black_box(&b)
            });
        }
        for bits in [
            960usize, 961, 1023, 1024, 1025, 1984, 1985, 2048, 3840, 3841, 4096,
        ] {
            let p = BigUint::from(1u8) << bits;
            let a = Rational::from_ratio(BigInt::from(&p - &p / 7919u32), 1u8.into())?;
            let b = a.clone();
            measure(&format!("{bits}/dense-square"), || {
                black_box(&a) * black_box(&b)
            });
        }
        for bits in [1024usize, 1536, 2048, 4096, 6144, 8192] {
            let a = Rational::from_ratio((BigInt::from(1u8) << bits) - 1u8, 1u8.into())?;
            measure(&format!("{bits}/integer-square"), || {
                black_box(&a) * black_box(&a)
            });
        }
        for (name, factor) in [
            ("4096/exact-odd", 3u64),
            ("4096/exact-even", 42),
            ("4096/exact-power", 1 << 47),
            ("4096/exact-limb", u64::MAX),
        ] {
            let n = (BigUint::from(1u8) << 4096usize) - 1u8;
            let a = Rational::from_ratio(BigInt::from(1u8), n * factor)?;
            let b = Rational::from_integer(factor as i128);
            measure(name, || black_box(&a) * black_box(&b));
        }
        let a = Rational::new(71, 84)?;
        let b = Rational::new(35, 132)?;
        measure("arbitrary/inline-add", || black_box(&a) + black_box(&b));
        let p = Rational::from_ratio(
            (BigInt::from(1u8) << 1024usize) + 1u8,
            BigUint::from(1u8) << 1024usize,
        )?;
        let q = p.checked_recip()?;
        measure("arbitrary/1024-cancel", || black_box(&p) * black_box(&q));
        let mut acc = Rational::from_ratio(BigInt::from(1u8) << 1024usize, 1u8.into())?;
        let one = Rational::ONE;
        measure("arbitrary/1024-accumulate-pair", || {
            let n = core::mem::replace(&mut acc, Rational::ZERO);
            acc = (black_box(n) + black_box(&one)) - black_box(&one);
            black_box(&acc);
        });
    }
    let price = decimal::Fixed64::<4>::from_raw(-125625);
    measure("fixed/decimal-denominator", || {
        black_box(price).to_rational()
    });
    let wide = decimal::Fixed256::<62>::from_i128(125625);
    measure("fixed/wide-decimal-denominator", || {
        black_box(wide).to_rational()
    });
    #[cfg(feature = "alloc")]
    {
        let price = decimal::Decimal::new(-125625, 4);
        measure("arbitrary/decimal-denominator", || {
            black_box(&price).to_rational()
        });
    }
    let third = decimal::Rational64::new(1, 3)?.widen();
    measure("fixed/round-third", || {
        decimal::Fixed64::<2>::from_rational_round(black_box(third), decimal::Rounding::HalfEven)
    });
    let lo = decimal::Rational64::new(3333, 10000)?;
    let hi = decimal::Rational64::new(3334, 10000)?;
    measure("64/interval", || {
        decimal::Rational64::simplest_between(black_box(lo), black_box(hi))
    });
    let pi = decimal::Rational64::new(355, 113)?;
    measure("64/joint-caps", || {
        black_box(pi).limit_bits(5, 3, decimal::RationalRounding::Nearest)
    });
    let square = decimal::Rational128::new(15241578750190521, 49)?;
    measure("128/sqrt", || black_box(square).sqrt_exact());
    let cx = decimal::RationalContext::new(31, 32, decimal::RationalRounding::Nearest)?;
    measure("128/context-mul", || {
        black_box(x).mul_round(black_box(x), cx)
    });
    let price = decimal::Rational128::new(9950, 91)?;
    let share = decimal::Rational128::new(-17, 360)?;
    measure("128/short-add", || {
        black_box(price).checked_add(black_box(share))
    });
    measure("128/short-cmp", || black_box(price).cmp(&black_box(share)));
    let long = decimal::Rational128::new((1 << 116) + 7, 3 << 118)?;
    let near = decimal::Rational128::new((1 << 116) + 9, 5 << 118)?;
    measure("128/long-add", || {
        black_box(long).checked_add(black_box(near))
    });
    measure("128/long-cmp", || black_box(long).cmp(&black_box(near)));
    measure("64/cmp", || black_box(a).cmp(&black_box(b)));
    measure("fixed/round-long", || {
        decimal::Fixed64::<2>::from_rational_round(
            black_box(long.widen()),
            decimal::Rounding::HalfEven,
        )
    });
    measure("d128/round-wide", || {
        decimal::d128::from_rational_round(black_box(w), decimal::Rounding::HalfEven)
    });
    let mixed = decimal::Fixed256::from_raw([
        0x9128301782,
        0xb01948729283,
        0x157982667820235,
        0x741283764302abf0,
    ]);
    let den = [
        0x199cb457a0b2d9b3,
        0x310872620af11c72,
        0x2217c82a4dab0033,
        0xd136682097b03857,
    ];
    measure("256/mixed-reduce", || {
        decimal::Rational256::new(black_box(mixed), black_box(den))
    });
    measure("256/short-denominator", || {
        decimal::Rational256::new(black_box(mixed), black_box([1000000007, 0, 0, 0]))
    });
    #[cfg(feature = "alloc")]
    {
        use decimal::{BigInt, BigUint, Rational};
        let p = Rational::from_ratio(
            (BigInt::from(1u8) << 4096usize) + 1u8,
            BigUint::from(1u8) << 4096usize,
        )?;
        let q = p.checked_recip()?;
        measure("arbitrary/4096-cancel", || black_box(&p) * black_box(&q));
    }
    let other = decimal::Rational128::new(67891, 1337)?;
    measure("128/unequal-div", || {
        black_box(x).checked_div(black_box(other))
    });
    Ok(())
}
