//! Independent integer vectors for the full-width limb paths.
use numkit::{ConversionError, Fixed256, Rounding, Scaled256};

const A: [u64; 4] = [
    0xffffffffffffff9b,
    0xffffffffffffffff,
    0xffffffffffffffff,
    0x7fffffffffffffff,
];
const B: [u64; 4] = [0x75bcd15, 0x0, 0x0, 0x4000000000000000];
const EVEN: Rounding = Rounding::HalfEven;

#[test]
fn four_word_fixed() {
    // A = 2^255 - 101, B = 2^254 + 123456789. Expected coefficients
    // are nearest-even integers to A*B/10^77 and A*10^18/B.
    const M: Result<Fixed256<77>, ConversionError> =
        Fixed256::<77>::from_raw(A).checked_mul(Fixed256::from_raw(B), EVEN);
    const Q: Result<Fixed256<18>, ConversionError> =
        Fixed256::<18>::from_raw(A).checked_div(Fixed256::from_raw(B), EVEN);
    assert_eq!(
        M.map(Fixed256::raw),
        Ok([
            0xdcdd1debbb377d70,
            0x59843db491eae037,
            0xfe682d9c82abd948,
            0x250db01d8321b8c2
        ])
    );
    assert_eq!(
        Q.map(Fixed256::raw),
        Ok([0x1bc16d674ec80000, 0x0, 0x0, 0x0])
    );
    assert_eq!(
        Fixed256::<18>::from_raw(A).checked_mul(Fixed256::from_raw(B), EVEN),
        Err(ConversionError::Range)
    );
}

#[test]
fn four_word_runtime() {
    const X: Scaled256 = Scaled256::new(A, 18);
    const Y: Scaled256 = Scaled256::new(B, 18);
    const M: Result<Scaled256, ConversionError> = X.checked_mul(Y, EVEN);
    const Q: Result<Scaled256, ConversionError> = X.checked_div(Y, EVEN);
    let fields = |x: Scaled256| (x.coefficient(), x.scale());
    // Drop 77 digits from the product, append 76 for the quotient.
    assert_eq!(
        M.map(fields),
        Ok((
            [
                0xdcdd1debbb377d70,
                0x59843db491eae037,
                0xfe682d9c82abd948,
                0x250db01d8321b8c2
            ],
            -41
        ))
    );
    assert_eq!(
        Q.map(fields),
        Ok((
            [
                0xfffffffffaea7e5a,
                0xeeeb4be2e32a1fff,
                0xec96957d0ca52f2,
                0x2c37994e23322b6a
            ],
            76
        ))
    );
    let min = Scaled256::new([0, 0, 0, 1 << 63], 0);
    for k in 0..=38 {
        let one = Scaled256::from_i128(10i128.pow(k), k as i32);
        assert_eq!(min.checked_div_exact(one).map(fields), Ok(fields(min)));
    }
}

#[test]
fn compact_product_limits() -> Result<(), ConversionError> {
    use numkit::{Fixed64, Fixed96};
    const ONE: Fixed64<8> = Fixed64::from_raw(100_000_000);
    const MIN: Result<Fixed64<8>, ConversionError> = Fixed64::MIN.checked_mul(ONE, EVEN);
    assert_eq!(MIN?, Fixed64::MIN);
    type F = Fixed96<9>;
    let one = F::from_raw(1_000_000_000)?;
    assert_eq!(F::MIN.checked_mul(one, EVEN)?, F::MIN);
    assert_eq!(
        F::MIN.checked_mul(F::from_raw(-one.raw())?, EVEN),
        Err(ConversionError::Range)
    );
    assert_eq!(
        F::MIN.checked_mul(F::MIN, Rounding::Down),
        Err(ConversionError::Range)
    );
    // One more place *can* accommodate an exact product above u128::MAX.
    type G = Fixed96<10>;
    let one = G::from_raw(10_000_000_000)?;
    assert_eq!(G::MIN.checked_mul(one, EVEN)?, G::MIN);
    for mode in [
        EVEN,
        Rounding::HalfUp,
        Rounding::HalfDown,
        Rounding::HalfCeiling,
        Rounding::HalfFloor,
        Rounding::Floor,
        Rounding::Ceiling,
        Rounding::Up,
        Rounding::Down,
        Rounding::ZeroFiveUp,
    ] {
        for a in [i64::MIN, i64::MAX, -15, -5, 0, 5, 15, 25, 35] {
            for b in [49_999_999, 50_000_000, 50_000_001, -50_000_000] {
                let small = Fixed64::<8>::from_raw(a).checked_mul(Fixed64::from_raw(b), mode)?;
                let big = Fixed256::<8>::from_i128(a.into())
                    .checked_mul(Fixed256::from_i128(b.into()), mode)?;
                assert_eq!(big, Fixed256::from_i128(small.raw().into()));
            }
        }
    }
    Ok(())
}

/// Products on either side of one and two words agree with the independent
/// kernel for constant expressions.
#[test]
fn compact_product_widths() -> Result<(), ConversionError> {
    use numkit::{Fixed96, Fixed128};
    let raws = [
        0,
        1,
        5,
        999_999_999,
        1_000_000_000,
        1_500_000_000,
        (1 << 32) - 1,
        1 << 32,
        i128::from(u64::MAX),
        1 << 64,
        500_000_000_000_000_000_000_000_005,
        (1 << 95) - 1,
    ];
    for mode in [
        EVEN,
        Rounding::HalfUp,
        Rounding::HalfDown,
        Rounding::HalfCeiling,
        Rounding::HalfFloor,
        Rounding::Floor,
        Rounding::Ceiling,
        Rounding::Up,
        Rounding::Down,
        Rounding::ZeroFiveUp,
    ] {
        for a in raws {
            for b in raws {
                for (a, b) in [(a, b), (-a, b), (-a, -b)] {
                    macro_rules! check {
                        ($x:expr, $y:expr, $($b:literal $out:literal),*) => {$({
                            let (x, y) = ($x, $y);
                            assert_eq!(
                                x.checked_mul_to::<$b, $out>(y, mode),
                                x.const_mul_to::<$b, $out>(y, mode),
                                "{a} {b} {mode:?}"
                            );
                        })*};
                    }
                    check!(Fixed96::<9>::from_raw(a)?, Fixed96::from_raw(b)?, 9 9, 9 0, 2 1, 19 9);
                    check!(Fixed128::<18>::from_raw(a), Fixed128::from_raw(b), 18 18, 1 0, 19 18);
                    // This cut leaves room for products above 128 bits.
                    check!(Fixed128::<19>::from_raw(a), Fixed128::from_raw(b), 19 19);
                }
            }
        }
    }
    Ok(())
}
