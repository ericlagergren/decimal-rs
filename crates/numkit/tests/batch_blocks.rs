//! Blocks agree with the scalar methods and keep the prefix contract.

use core::iter::repeat_with;

use numkit::{
    ConversionError, DecimalConvert, Fixed32, Fixed64, Fixed128, Rounding, batch::BatchError,
};

const MODES: [Rounding; 10] = [
    Rounding::HalfEven,
    Rounding::HalfUp,
    Rounding::HalfDown,
    Rounding::HalfCeiling,
    Rounding::HalfFloor,
    Rounding::Down,
    Rounding::Up,
    Rounding::Ceiling,
    Rounding::Floor,
    Rounding::ZeroFiveUp,
];

struct Random(u64);

impl Random {
    fn word(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// Up to `bits` significant bits, with extra ties, zeros and limits.
    fn coefficient(&mut self, bits: u32) -> i128 {
        let wide = (i128::from(self.word()) << 64 | i128::from(self.word())) >> (128 - bits);
        match self.word() % 8 {
            0 => wide / 100 * 100 + 50,
            1 => wide % 100,
            2 => 0,
            _ => wide,
        }
    }
}

/// Collect the scalar results up to the first error.
fn scalar<T>(
    rows: impl Iterator<Item = Result<T, ConversionError>>,
) -> (Vec<T>, Option<BatchError>) {
    let mut out = Vec::new();
    for (index, row) in rows.enumerate() {
        match row {
            Ok(x) => out.push(x),
            Err(error) => return (out, Some(BatchError::Row { index, error })),
        }
    }
    (out, None)
}

macro_rules! compare {
    ($name:ident, $t:ident, $n:ty, $bits:expr) => {
        #[test]
        fn $name() {
            let mut rng = Random(0x2545_f491_4f6c_dd1d);
            // Results that the scalar methods accept and reject.
            let mut seen = [0; 2];
            for round in 0..600 {
                let len = [0, 1, 7, 8, 63, 64, 65, 79, 200, 700][round % 10];
                let bits = $bits[round % $bits.len()];
                let a: Vec<$t<3>> = repeat_with(|| $t::from_raw(rng.coefficient(bits) as $n))
                    .take(len)
                    .collect();
                let b: Vec<$t<3>> = repeat_with(|| $t::from_raw(rng.coefficient(bits) as $n))
                    .take(len)
                    .collect();
                let c: Vec<$t<1>> = b.iter().map(|x| $t::from_raw(x.raw())).collect();
                let mode = MODES[round % MODES.len()];
                macro_rules! check {
                    ($out:literal, |$z:ident| $batch:expr, $rows:expr) => {{
                        let mut $z = vec![$t::<$out>::from_raw(-1); len];
                        let result = $batch;
                        let (rows, error) = scalar($rows);
                        assert_eq!(result.err(), error);
                        assert_eq!($z[..rows.len()], rows);
                        assert!($z[rows.len()..].iter().all(|x| x.raw() == -1));
                        seen[usize::from(error.is_some())] += 1;
                    }};
                }
                let pairs = || a.iter().zip(&b);
                let mixed = || a.iter().zip(&c);
                check!(
                    3,
                    |z| $t::batch_add(&a, &b, &mut z),
                    pairs().map(|(a, b)| a.checked_add(*b))
                );
                check!(
                    3,
                    |z| $t::batch_sub(&a, &b, &mut z),
                    pairs().map(|(a, b)| a.checked_sub(*b))
                );
                check!(
                    3,
                    |z| $t::batch_mul_to(&a, &c, &mut z, mode),
                    mixed().map(|(a, b)| a.checked_mul_to(*b, mode))
                );
                check!(
                    0,
                    |z| $t::batch_mul_to(&a, &c, &mut z, mode),
                    mixed().map(|(a, b)| a.checked_mul_to(*b, mode))
                );
                check!(
                    4,
                    |z| $t::batch_mul_to(&a, &c, &mut z, mode),
                    mixed().map(|(a, b)| a.checked_mul_to(*b, mode))
                );
                check!(
                    5,
                    |z| $t::batch_mul_to(&a, &c, &mut z, mode),
                    mixed().map(|(a, b)| a.checked_mul_to(*b, mode))
                );
                check!(
                    -20,
                    |z| $t::batch_mul_to(&a, &c, &mut z, mode),
                    mixed().map(|(a, b)| a.checked_mul_to(*b, mode))
                );
                check!(
                    0,
                    |z| $t::batch_rescale(&a, &mut z, mode),
                    a.iter().map(|x| $t::try_from_rounded(x, mode))
                );
                check!(
                    3,
                    |z| $t::batch_rescale(&a, &mut z, mode),
                    a.iter().map(|x| $t::try_from_rounded(x, mode))
                );
                check!(
                    7,
                    |z| $t::batch_rescale(&a, &mut z, mode),
                    a.iter().map(|x| $t::try_from_rounded(x, mode))
                );
                check!(
                    -20,
                    |z| $t::batch_rescale(&a, &mut z, mode),
                    a.iter().map(|x| $t::try_from_rounded(x, mode))
                );
                check!(
                    30,
                    |z| $t::batch_rescale(&a, &mut z, mode),
                    a.iter().map(|x| $t::try_from_rounded(x, mode))
                );

                check!(
                    3,
                    |z| $t::batch_mul(&a, &b, &mut z, mode),
                    pairs().map(|(a, b)| a.checked_mul(*b, mode))
                );
                // Totals beyond i128 have their own test.
                let total = a
                    .iter()
                    .try_fold(0i128, |sum, x| sum.checked_add(i128::from(x.raw())));
                if let Some(total) = total {
                    let expected = <$n>::try_from(total).map($t::from_raw);
                    assert_eq!(
                        $t::batch_sum(&a),
                        expected.map_err(|_| ConversionError::Range)
                    );
                }
            }
            assert!(seen.iter().all(|&n| n > 100), "{seen:?}");
        }
    };
}

compare!(fixed32, Fixed32, i32, [8, 16, 19, 31, 32]);
compare!(fixed64, Fixed64, i64, [16, 31, 32, 40, 51, 63, 64]);
compare!(
    fixed128,
    Fixed128,
    i128,
    [16, 31, 40, 64, 100, 115, 127, 128]
);

/// Every tie and its neighbors in every mode, next to the fast-path limit.
#[test]
fn ties() {
    let near = (i64::MAX / 1000 - 20) * 1000;
    let a: Vec<Fixed64<3>> = [-near - 5000, -5000, near]
        .into_iter()
        .flat_map(|start| (0..10_000).map(move |i| Fixed64::from_raw(start + i)))
        .collect();
    for mode in MODES {
        let mut out = vec![Fixed64::<0>::ZERO; a.len()];
        Fixed64::batch_rescale(&a, &mut out, mode).unwrap();
        for (x, y) in a.iter().zip(&out) {
            assert_eq!(Fixed64::try_from_rounded(x, mode), Ok(*y), "{x} {mode:?}");
        }
    }
}

#[test]
fn sums_past_the_range() {
    let rows = |x| vec![x; 1000];
    for max in [Fixed128::<2>::MAX, Fixed128::MIN] {
        assert_eq!(Fixed128::batch_sum(&rows(max)), Err(ConversionError::Range));
        let opposite = Fixed128::from_raw(!max.raw());
        let mut all = rows(max);
        all.extend(rows(opposite));
        assert_eq!(Fixed128::batch_sum(&all), Ok(Fixed128::from_raw(-1000)));
        all.push(opposite);
        let total = opposite.raw().checked_sub(1000).map(Fixed128::from_raw);
        assert_eq!(Fixed128::batch_sum(&all).ok(), total);
    }
    assert_eq!(Fixed64::<2>::batch_sum(&[Fixed64::MIN; 2]).ok(), None);
    assert_eq!(Fixed64::<2>::batch_sum(&[]), Ok(Fixed64::ZERO));
}

/// The same kernels run in constant expressions.
#[test]
fn constants() {
    type T = Fixed64<2>;
    const ROWS: usize = 75;
    const fn half(x: T) -> [Fixed64<0>; ROWS] {
        let mut out = [Fixed64::ZERO; ROWS];
        let mut sum = [T::ZERO; ROWS];
        assert!(T::batch_add(&[x; ROWS], &[x; ROWS], &mut sum).is_ok());
        assert!(T::batch_rescale(&sum, &mut out, Rounding::HalfEven).is_ok());
        out
    }
    const OUT: [Fixed64<0>; ROWS] = half(T::from_raw(125));
    assert_eq!(OUT, [Fixed64::from_raw(2); ROWS]);
}

/// A failure in a later block keeps its position in the whole slice.
#[test]
fn failed_row() {
    let a = vec![Fixed64::<2>::MAX; 1000];
    let mut b = vec![Fixed64::ZERO; 1000];
    b[777] = Fixed64::from_raw(1);
    let mut out = vec![Fixed64::ZERO; 1000];
    let error = BatchError::Row {
        index: 777,
        error: ConversionError::Range,
    };
    assert_eq!(Fixed64::batch_add(&a, &b, &mut out), Err(error));
    assert_eq!(out[..777], a[..777]);
    assert!(out[777..].iter().all(|x| *x == Fixed64::ZERO));
}

/// Products on both sides of 2^63, where the fast path must stop.
#[test]
fn product_limit() {
    fn check<const S: i16, const OUT: i16>(a: i64, b: i64) {
        let (a, b) = (Fixed64::<S>::from_raw(a), Fixed64::<0>::from_raw(b));
        for mode in MODES {
            let mut out = [Fixed64::<OUT>::ZERO; 64];
            let result = Fixed64::batch_mul_to(&[a; 64], &[b; 64], &mut out, mode);
            let expected = a.checked_mul_to(b, mode);
            let error = |error| BatchError::Row { index: 0, error };
            assert_eq!(result.map(|()| out[63]), expected.map_err(error));
        }
    }
    let word = i64::from(u32::MAX);
    for a in [word, word >> 1, (word >> 1) + 1, i64::MAX, i64::MIN] {
        for b in [1, 2, word, -word, i64::MIN] {
            check::<0, 0>(a, b);
            check::<2, 1>(a, b);
            check::<18, 0>(a, b);
            check::<19, 0>(a, b);
        }
    }
}

/// The magnitude of the minimum does not fit the signed type. At equal
/// scales it still passes through the block unchanged.
#[test]
fn minimum_at_equal_scales() -> Result<(), BatchError> {
    const fn copy() -> Result<[Fixed32<2>; 9], BatchError> {
        let mut out = [Fixed32::ZERO; 9];
        match Fixed32::batch_rescale(&[Fixed32::<2>::MIN; 9], &mut out, Rounding::HalfEven) {
            Ok(()) => Ok(out),
            Err(e) => Err(e),
        }
    }
    const COPY: Result<[Fixed32<2>; 9], BatchError> = copy();
    assert_eq!(COPY?, [Fixed32::MIN; 9]);
    for mode in MODES {
        let mut out = [Fixed32::<2>::ZERO; 3];
        Fixed32::batch_rescale(&[Fixed32::<2>::MIN; 3], &mut out, mode)?;
        assert_eq!(out, [Fixed32::MIN; 3]);
        let mut out = [Fixed64::<2>::ZERO; 3];
        Fixed64::batch_rescale(&[Fixed64::<2>::MIN; 3], &mut out, mode)?;
        assert_eq!(out, [Fixed64::MIN; 3]);
        let mut out = [Fixed128::<2>::ZERO; 3];
        Fixed128::batch_rescale(&[Fixed128::<2>::MIN; 3], &mut out, mode)?;
        assert_eq!(out, [Fixed128::MIN; 3]);
    }
    Ok(())
}

#[test]
fn full_width_32_minima_and_overflow_prefix() {
    type F = Fixed32<10>;
    let a = [F::MIN; 35];
    let mut b = [F::MIN; 35];
    b[1] = F::MAX;
    b[17] = F::from_raw(1);
    for mode in MODES {
        let mut out = [F::ZERO; 35];
        assert_eq!(F::batch_mul(&a, &b, &mut out, mode), Ok(()));
        for ((x, y), got) in a.into_iter().zip(b).zip(out) {
            assert_eq!(x.checked_mul(y, mode), Ok(got));
        }
    }
    type G = Fixed32<0>;
    let mut a = [G::from_raw(3); 35];
    let mut b = [G::from_raw(-2); 35];
    a[21] = G::MIN;
    b[21] = G::MIN;
    let mut out = [G::MAX; 35];
    assert_eq!(
        G::batch_mul(&a, &b, &mut out, Rounding::Down),
        Err(BatchError::Row {
            index: 21,
            error: ConversionError::Range
        })
    );
    assert_eq!(out[..21], [G::from_raw(-6); 21]);
    assert_eq!(out[21..], [G::MAX; 14]);
}
