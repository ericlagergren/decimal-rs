//! Native kernel timings. Each row checks that every operation succeeds.
//! Prices and full-width products have different representability constraints.
use std::{hint::black_box, time::Instant};

use decimal::{
    Bid32, Bid64, Compact64, ConversionError, DotNetDecimal, Dpd64, Fixed32, Fixed64, Fixed96,
    Fixed128, Fixed256, Rounding, Scaled96, Scaled128, Scaled256,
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

/// Exercise both exponent parities and the early return for short squares.
/// Generate the same inputs on each run, outside the timed loop.
fn square_roots() -> Result<(), ConversionError> {
    let mut seed = 0xf791_2e65;
    macro_rules! roots {
        ($ty:ident) => {{
            for case in ["full", "short", "square"] {
                let mut inputs = Vec::with_capacity(COUNT);
                for i in 0..COUNT {
                    let mut text = match case {
                        "square" => (next(&mut seed) % 3000 + 1).pow(2).to_string(),
                        "short" => (next(&mut seed) % 99999 + 1).to_string(),
                        _ => {
                            let mut s = (next(&mut seed) % 9 + 1).to_string();
                            for _ in 1..decimal::$ty::DIGITS {
                                s.push(char::from(b'0' + (next(&mut seed) % 10) as u8));
                            }
                            s
                        }
                    };
                    if case != "square" && i % 2 == 0 {
                        text.push_str("e-1");
                    }
                    let x = decimal::$ty::parse_exact(&text)?;
                    inputs.push((x, x));
                }
                let name = format!("{}/sqrt/{case}", stringify!($ty));
                measure(&name, &inputs, |x, _| Ok(x.sqrt()))?;
            }
        }};
    }
    roots!(Bid32);
    roots!(Bid64);
    roots!(Bid96);
    roots!(Bid128);
    roots!(Bid256);
    Ok(())
}

fn main() -> Result<(), ConversionError> {
    square_roots()?;
    // Time repeated finalization of a sparse summary separately
    // from constructing it. Counts are per query, not per row.
    for (name, gap) in [("variance/dense", 0), ("variance/sparse", 300)] {
        let mut state = decimal::ExactVariance::<decimal::Bid256, 64>::new();
        for i in -2..=2 {
            let value = format!(
                "{}{}e{}",
                if i < 0 { "-" } else { "" },
                "1234567890".repeat(7),
                i * gap
            );
            state.push(decimal::Bid256::parse_exact(&value)?)?;
        }
        let mut times = [0u128; 11];
        for time in &mut times {
            let start = Instant::now();
            for _ in 0..64 {
                let _ = black_box(black_box(&state).variance(decimal::Population::Sample)?);
            }
            *time = start.elapsed().as_nanos();
        }
        times.sort_unstable();
        println!("{name} {:.3}", times[5] as f64 / 64.0);
    }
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
    // A full-width block times another. Scale 10 also admits MIN × MIN.
    type Row = Fixed32<10>;
    let mut rows =
        || core::array::from_fn::<_, COUNT, _>(|_| Row::from_raw(signed(&mut seed, 32) as i32));
    let (mut a, mut b) = (rows(), rows());
    let mut out = [Row::ZERO; COUNT];
    for name in ["batch32/full", "batch32/min"] {
        if name == "batch32/min" {
            for (x, y) in a.iter_mut().zip(&mut b).step_by(8) {
                *x = Row::MIN;
                *y = Row::MIN;
            }
        }
        let mut times = [0u128; 11];
        for time in &mut times {
            let start = Instant::now();
            for _ in 0..128 {
                Row::batch_mul(black_box(&a), black_box(&b), black_box(&mut out), MODE)
                    .map_err(|_| ConversionError::Range)?;
                black_box(&out);
            }
            *time = start.elapsed().as_nanos();
        }
        times.sort_unstable();
        println!("{name} {:.3}", times[5] as f64 / (128 * COUNT) as f64);
    }
    both!(
        "fixed32s9",
        Fixed32::<9>::from_raw(signed(&mut seed, 32) as i32)
    );
    both!(
        "fixed128s38",
        Fixed128::<38>::from_raw(signed(&mut seed, 128))
    );
    // Every interchange operand has its full decimal precision.
    macro_rules! interchange {
        ($name:literal,$ty:ty,$decade:literal) => {{
            let mut number = || {
                let coefficient = $decade + next(&mut seed) % (9 * $decade);
                <$ty>::parse_exact(&coefficient.to_string())
            };
            let inputs = pairs!(number()?, number()?);
            measure($name, &inputs, |a, b| Ok(a.div_round(b, MODE)))?;
        }};
    }
    interchange!("bid32/div", Bid32, 1_000_000);
    interchange!("bid64/div", Bid64, 1_000_000_000_000_000);
    interchange!("dpd64/div", Dpd64, 1_000_000_000_000_000);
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

    // Format outside the clock. Each fresh input has a four-word magnitude.
    let wide_text: Vec<_> = (0..COUNT)
        .map(|_| Fixed256::<18>::from_raw(wide(&mut seed)).to_string())
        .collect();
    let texts: Vec<_> = wide_text.iter().map(|s| (s.as_str(), s.as_str())).collect();
    measure("fixed256s18/parse", &texts, |s, _| {
        Fixed256::<18>::parse_exact(s)
    })?;
    let long: Vec<_> = wide_text
        .iter()
        .map(|s| format!("{s}{}1", "0".repeat(160)))
        .collect();
    let texts: Vec<_> = long.iter().map(|s| (s.as_str(), s.as_str())).collect();
    measure("fixed256s18/guard", &texts, |s, _| {
        Fixed256::<18>::parse_round(s, MODE)
    })?;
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
