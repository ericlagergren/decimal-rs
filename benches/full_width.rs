//! Native kernel timings. Each row checks that every operation succeeds.
//! Prices and full-width products have different representability constraints.
use std::{hint::black_box, time::Instant};

use decimal::{
    Compact64, ConversionError, DotNetDecimal, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256,
    Rounding, Scaled96, Scaled128, Scaled256,
};

const MODE: Rounding = Rounding::HalfEven;
const COUNT: usize = 2048;

fn measure<T: Copy, U>(
    name: &str,
    pairs: &[(T, T)],
    op: impl Fn(T, T) -> Result<U, ConversionError>,
) -> Result<(), ConversionError> {
    for &(a, b) in pairs {
        black_box(op(a, b)?);
    }
    let mut times = [0u128; 11];
    for elapsed in &mut times {
        let start = Instant::now();
        for _ in 0..128 {
            for &(a, b) in black_box(pairs) {
                let _ = black_box(op(a, b));
            }
        }
        *elapsed = start.elapsed().as_nanos();
    }
    times.sort_unstable();
    println!("{name} {:.3}", times[5] as f64 / (128 * pairs.len()) as f64);
    Ok(())
}

fn next(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

// Magnitudes in [1/2, 5/8) of the signed limit. Every magnitude uses
// its highest available bit. Vary the signs independently.
fn signed(seed: &mut u64, bits: u32) -> i128 {
    let n = ((next(seed) as u128) << 64) | next(seed) as u128;
    let m = ((1u128 << (bits - 2)) | (n >> (132 - bits))) as i128;
    if n & 1 == 0 { m } else { -m }
}

fn wide(seed: &mut u64) -> [u64; 4] {
    let hi = signed(seed, 128);
    [next(seed), next(seed), hi as u64, (hi >> 64) as u64]
}

// A positive magnitude with exactly bits - 1 significant bits.
fn fraction(seed: &mut u64, bits: u32) -> [u64; 4] {
    let mut words = [0; 4];
    for (i, w) in words.iter_mut().enumerate() {
        let n = (bits - 1).saturating_sub(64 * i as u32).min(64);
        if n > 0 {
            *w = (next(seed) >> (64 - n)) | (1 << (n - 1));
        }
    }
    words
}

fn main() -> Result<(), ConversionError> {
    let mut seed = 0xA8A67FA001;
    macro_rules! pairs {
        ($a:expr, $b:expr) => {{
            let mut pairs = Vec::with_capacity(COUNT);
            for _ in 0..COUNT {
                pairs.push(($a, $b));
            }
            pairs
        }};
    }
    macro_rules! both {
        ($name:literal, $x:expr) => {{
            let pairs = pairs!($x, $x);
            measure(concat!($name, "/mul"), &pairs, |a, b| {
                a.checked_mul(b, MODE)
            })?;
            measure(concat!($name, "/div"), &pairs, |a, b| {
                a.checked_div(b, MODE)
            })?;
        }};
    }
    both!(
        "fixed32s9",
        Fixed32::<9>::from_raw(signed(&mut seed, 32) as i32)
    );
    both!(
        "fixed128s38",
        Fixed128::<38>::from_raw(signed(&mut seed, 128))
    );
    both!("compact64", Compact64::new(signed(&mut seed, 56), 8)?);
    both!("scaled96", Scaled96::new(signed(&mut seed, 96), 9)?);
    both!("scaled128", Scaled128::new(signed(&mut seed, 128), 19));
    both!("scaled256", Scaled256::new(wide(&mut seed), 18));
    // Controls for the two regressions from the shared kernel.
    let small = pairs!(
        Fixed64::<2>::from_raw(signed(&mut seed, 22) as i64),
        Fixed64::<2>::from_raw(signed(&mut seed, 22) as i64)
    );
    measure("fixed64s2/price", &small, |a, b| a.checked_mul(b, MODE))?;
    let mid = pairs!(
        Fixed64::<8>::from_raw(signed(&mut seed, 43) as i64),
        Fixed64::<8>::from_raw(signed(&mut seed, 43) as i64)
    );
    measure("fixed64s8/medium", &mid, |a, b| {
        a.checked_mul(b, Rounding::HalfUp)
    })?;
    let mid = pairs!(
        Fixed96::<9>::from_raw(signed(&mut seed, 66))?,
        Fixed96::<9>::from_raw(signed(&mut seed, 56))?
    );
    measure("fixed96s9/medium", &mid, |a, b| {
        a.checked_mul(b, Rounding::HalfUp)
    })?;
    let net = pairs!(
        DotNetDecimal::new(false, signed(&mut seed, 97).unsigned_abs(), 16)?,
        DotNetDecimal::new(true, signed(&mut seed, 97).unsigned_abs(), 16)?
    );
    measure("dotnet/mul", &net, DotNetDecimal::checked_mul)?;
    measure("dotnet/div", &net, DotNetDecimal::checked_div)?;

    // Same-scale full × full exceeds the output at small scales. Time
    // full × fraction, full / full and full × full separately.
    macro_rules! fixed {
        ($name:literal, $a:expr, $b:expr) => {{
            let full = pairs!($a, $a);
            let mixed = pairs!($a, $b);
            measure(concat!($name, "/div"), &full, |a, b| a.checked_div(b, MODE))?;
            measure(concat!($name, "/mixed"), &mixed, |a, b| {
                a.checked_mul(b, MODE)
            })?;
        }};
    }
    fixed!(
        "fixed64s8",
        Fixed64::<8>::from_raw(signed(&mut seed, 64) as i64),
        Fixed64::from_raw(signed(&mut seed, 27) as i64)
    );
    fixed!(
        "fixed96s9",
        Fixed96::<9>::from_raw(signed(&mut seed, 96))?,
        Fixed96::from_raw(signed(&mut seed, 30))?
    );
    fixed!(
        "fixed128s19",
        Fixed128::<19>::from_raw(signed(&mut seed, 128)),
        Fixed128::from_raw(signed(&mut seed, 64))
    );
    fixed!(
        "fixed256s18",
        Fixed256::<18>::from_raw(wide(&mut seed)),
        Fixed256::from_i128(signed(&mut seed, 61))
    );
    macro_rules! narrow_cut {
        ($k:literal, $bits:literal) => {{
            let mixed = pairs!(
                Fixed128::<$k>::from_raw(signed(&mut seed, 128)),
                Fixed128::from_raw(signed(&mut seed, $bits))
            );
            measure(
                concat!("fixed128s", stringify!($k), "/cut"),
                &mixed,
                |a, b| a.checked_mul(b, MODE),
            )?;
        }};
    }
    narrow_cut!(19, 64);
    narrow_cut!(20, 67);
    narrow_cut!(27, 90);
    narrow_cut!(28, 94);
    // Operand widths keep the rescaled result representable at every
    // transition. The left input always fills the signed coefficient.
    macro_rules! transition {
        ($k:literal,$bits:literal) => {{
            let mixed = pairs!(
                Fixed256::<$k>::from_raw(wide(&mut seed)),
                Fixed256::from_raw(fraction(&mut seed, $bits))
            );
            measure(
                concat!("fixed256s", stringify!($k), "/cut"),
                &mixed,
                |a, b| a.checked_mul(b, MODE),
            )?;
        }};
    }
    transition!(19, 64);
    transition!(20, 67);
    transition!(27, 90);
    transition!(28, 94);
    transition!(38, 127);
    transition!(39, 130);
    transition!(55, 183);
    transition!(56, 187);
    transition!(57, 190);
    transition!(58, 193);
    let full = pairs!(
        Fixed64::<19>::from_raw(signed(&mut seed, 64) as i64),
        Fixed64::<19>::from_raw(signed(&mut seed, 64) as i64)
    );
    measure("fixed64s19/mul", &full, |a, b| a.checked_mul(b, MODE))?;
    let full = pairs!(
        Fixed96::<29>::from_raw(signed(&mut seed, 96))?,
        Fixed96::<29>::from_raw(signed(&mut seed, 96))?
    );
    measure("fixed96s29/mul", &full, |a, b| a.checked_mul(b, MODE))?;
    let full = pairs!(
        Fixed256::<77>::from_raw(wide(&mut seed)),
        Fixed256::<77>::from_raw(wide(&mut seed))
    );
    measure("fixed256s77/mul", &full, |a, b| a.checked_mul(b, MODE))?;
    // Exact quotients 1, 1/2 and 1/8 with four-word denominators.
    let denominators: Vec<_> = (0..COUNT).map(|_| wide(&mut seed)).collect();
    for (name, places) in [
        ("scaled256/equal", 0),
        ("scaled256/half", 1),
        ("scaled256/eighth", 3),
    ] {
        let exact: Vec<_> = denominators
            .iter()
            .map(|&mut_words| {
                let mut m = mut_words;
                m[0] &= !7;
                let denominator = Scaled256::new(m, 18);
                let numerator =
                    denominator.checked_div_exact(Scaled256::from_i128(1 << places, 0))?;
                Ok((numerator, denominator))
            })
            .collect::<Result<_, ConversionError>>()?;
        measure(name, &exact, |a, b| a.checked_div(b, MODE))?;
    }
    let exact: Vec<_> = (0..COUNT)
        .map(|_| {
            let x = signed(&mut seed, 128) & !1;
            (Scaled128::new(x / 2, 9), Scaled128::new(x, 9))
        })
        .collect();
    measure("scaled128/half", &exact, |a, b| a.checked_div(b, MODE))?;
    Ok(())
}
