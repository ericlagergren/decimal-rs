//! Shares against an exact largest-remainder reference.

use core::num::NonZeroUsize;

use decimal::{ConversionError, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric};

/// Sort by the discarded fraction, then by position.
fn reference(amount: i128, weights: &[u128]) -> Vec<i128> {
    let total: u128 = weights.iter().sum();
    let m = amount.unsigned_abs();
    let mut shares: Vec<u128> = weights.iter().map(|w| m * w / total).collect();
    let mut order: Vec<usize> = (0..weights.len()).collect();
    order.sort_by_key(|&i| core::cmp::Reverse(m * weights[i] % total));
    let units = (m - shares.iter().sum::<u128>()) as usize;
    for &i in &order[..units] {
        shares[i] += 1;
    }
    shares
        .iter()
        .map(|&x| x as i128 * amount.signum())
        .collect()
}

fn random(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

#[test]
fn matches_the_reference() {
    let mut seed = 0x9e37_79b9_7f4a_7c15;
    for round in 0..4_000 {
        let n = 1 + random(&mut seed) as usize % 12;
        // Small weights and amounts produce many ties.
        let bits = [2, 8, 31, 60][round % 4];
        let mut weights: Vec<u64> = (0..n).map(|_| random(&mut seed) >> (64 - bits)).collect();
        weights[0] |= 1;
        let amount = random(&mut seed) as i32 >> (random(&mut seed) % 31);
        let wide: Vec<u128> = weights.iter().map(|&w| w.into()).collect();
        let expected = reference(amount.into(), &wide);

        let mut out = vec![Fixed32::<2>::ZERO; n];
        Fixed32::from_raw(amount)
            .allocate_into(&weights, &mut out)
            .unwrap();
        assert!(out.iter().map(|x| i128::from(x.raw())).eq(expected.clone()));

        // Wide weights in the same ratio take the wide division.
        let scaled: Vec<Fixed256<9>> = wide
            .iter()
            .map(|&w| {
                let [low, high] = [w as u64, (w >> 64) as u64];
                Fixed256::from_raw([0, low, high, 0])
            })
            .collect();
        let mut out = vec![Fixed128::<0>::ZERO; n];
        Fixed128::from_raw(amount.into())
            .allocate_into(&scaled, &mut out)
            .unwrap();
        assert!(out.iter().map(|x| x.raw()).eq(expected));
    }
}

#[test]
fn limits() {
    let out = &mut [Fixed64::<2>::ZERO; 2];
    Fixed64::MIN.allocate_into(&[0u8, 9], out).unwrap();
    assert_eq!(*out, [Fixed64::ZERO, Fixed64::MIN]);
    Fixed64::MIN.allocate_into(&[u128::MAX; 2], out).unwrap();
    assert_eq!(out.map(Fixed64::raw), [i64::MIN / 2; 2]);

    let wide = &mut [Fixed256::<0>::ZERO; 3];
    Fixed256::MIN
        .allocate_into(&[Fixed256::<0>::MAX; 3], wide)
        .unwrap();
    let [a, b, c] = *wide;
    let sum = a.checked_add(b).and_then(|x| x.checked_add(c));
    assert_eq!(sum, Ok(Fixed256::MIN));

    let before = *out;
    let x = Fixed64::from_raw(100);
    assert_eq!(x.allocate_into(&[1u8], out), Err(ConversionError::Invalid));
    assert_eq!(
        x.allocate_into(&[0u8; 2], out),
        Err(ConversionError::DivisionByZero)
    );
    let negative = [Fixed64::<0>::from_raw(2), Fixed64::from_raw(-1)];
    assert_eq!(
        x.allocate_into(&negative, out),
        Err(ConversionError::Invalid)
    );
    assert_eq!(*out, before);
    assert_eq!(
        x.allocate_into::<u8>(&[], &mut []),
        Err(ConversionError::DivisionByZero)
    );
}

#[test]
fn even_shares() {
    for amount in [0, 1, 7, -7, 1000, i32::MAX, i32::MIN] {
        for count in [1usize, 2, 3, 7, 1000] {
            let x = Fixed32::<2>::from_raw(amount);
            let shares = x.allocate_evenly(NonZeroUsize::new(count).unwrap());
            assert_eq!(shares.len(), count);
            let even: Vec<_> = shares.collect();
            let mut weighted = vec![Fixed32::ZERO; count];
            x.allocate_into(&vec![1u8; count], &mut weighted).unwrap();
            assert_eq!(even, weighted);
            assert_eq!(
                even.iter().map(|x| i64::from(x.raw())).sum::<i64>(),
                i64::from(amount)
            );
        }
    }
    let three = NonZeroUsize::new(3).unwrap();
    let total = Fixed96::<4>::from_raw(-10).unwrap();
    assert!(
        total
            .allocate_evenly(three)
            .map(Fixed96::raw)
            .eq([-4, -3, -3])
    );
    let total = Numeric::<2, 1>::from_i128(99).unwrap();
    assert!(
        total
            .allocate_evenly(three)
            .map(|x| x.to_string())
            .eq(["3.3"; 3])
    );
}

#[cfg(feature = "alloc")]
#[test]
fn collected() {
    let shares = Fixed64::<2>::from_raw(1000)
        .allocate(&[50u32, 30, 20])
        .unwrap();
    assert!(shares.iter().map(|x| x.raw()).eq([500, 300, 200]));
}
