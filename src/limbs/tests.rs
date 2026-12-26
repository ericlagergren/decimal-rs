use ruint::Uint;

use super::{
    Divisor, accumulate, digits, divide, divide_power, far, mul, powers, reciprocals, root, split,
    split_far, sub, sub_pair, word,
};

/// Fewer random cases without optimization, where each takes far longer.
const fn cases(n: usize) -> usize {
    if cfg!(debug_assertions) { n / 50 } else { n }
}

/// Edge limbs and a simple mixing generator.
fn limb(state: &mut u64) -> u64 {
    *state = state.wrapping_mul(0xd134_2543_de82_ef95).wrapping_add(1);
    let x = *state ^ (*state >> 29);
    [0, 1, u64::MAX, 1 << 63, x, x, x >> 40, x][(x % 8) as usize]
}

/// Join halves as an independent integer type.
fn join<const N: usize, const B: usize, const L: usize>(a: Pair<N>) -> Uint<B, L> {
    let mut z = [0; L];
    z[..N].copy_from_slice(&a.0);
    z[N..].copy_from_slice(&a.1);
    Uint::from_limbs(z)
}
type Pair<const N: usize> = ([u64; N], [u64; N]);

fn check<const N: usize, const B: usize, const L: usize, const T: usize, const C: usize>(p: usize) {
    let (tens, cuts) = (powers::<N, T>(), reciprocals::<N, C>(p));
    let ten = Uint::<B, L>::from(10);
    let mut state = N as u64;
    for _ in 0..cases(20_000) {
        let mut next = || core::array::from_fn::<u64, N, _>(|_| limb(&mut state));
        let (a, b, c) = (next(), next(), next());
        let (x, y) = (join::<N, B, L>((a, [0; N])), join::<N, B, L>((b, [0; N])));
        assert_eq!(join::<N, B, L>(mul(a, b)), x * y);
        assert_eq!(sub(a, b, false).1, x < y);
        for subtract in [false, true] {
            let m = mul(a, [c[0] >> 1; N].map(|d| d >> 8));
            if N == 1 && m.1[0] >> 62 != 0 {
                continue;
            }
            let (lo, hi, negative) = accumulate(m, (b, [0; N]), subtract);
            let (m, z) = (join::<N, B, L>(m), join::<N, B, L>((lo, hi)));
            let want = match (subtract, m >= y) {
                (false, _) => (m + y, false),
                (true, true) => (m - y, false),
                (true, false) => (y - m, true),
            };
            if (z, negative) != want {
                assert!(!subtract && m.checked_add(y).is_none(), "{m} {y}");
            }
        }
        for (k, t) in cuts.iter().enumerate().skip(1) {
            // Include the largest dividend and both sides of a multiple.
            let d = ten.pow(Uint::from(k));
            let bound = d * ten.pow(Uint::from(p));
            let (q, _) = (join::<N, B, L>((a, b)) % bound).div_rem(d);
            for m in [
                bound - Uint::from(1),
                q * d,
                q * d + d - Uint::from(1),
                q * d + x % d,
            ] {
                let l = m.as_limbs();
                let half = |i: usize| core::array::from_fn(|j| l[i + j]);
                let (q, r) = split((half(0), half(N)), t);
                let (u, v) = m.div_rem(d);
                assert_eq!(join::<N, B, L>((q, [0; N])), u, "{m} / 10^{k}");
                assert_eq!(join::<N, B, L>((r, [0; N])), v, "{m} % 10^{k}");
                if !m.is_zero() {
                    let n = m.to_string().len();
                    assert_eq!(digits((half(0), half(N)), &tens), n);
                }
            }
        }
    }
}

/// Divisors and digits next to every correction step.
fn check_divide<const N: usize, const B: usize, const L: usize>() {
    let mut state = 7 * N as u64;
    for i in 0..cases(400_000) {
        let mut next = || core::array::from_fn::<u64, N, _>(|_| limb(&mut state));
        let (mut d, q, x) = (next(), next(), next());
        let mut skip = i % (64 * N);
        for l in d.iter_mut().rev() {
            // Vary the length of the divisor.
            *l = if skip >= 64 { 0 } else { *l >> skip };
            skip = skip.saturating_sub(64);
        }
        if d == [0; N] {
            d[0] = 1;
        }
        let wide = |a| join::<N, B, L>((a, [0; N]));
        let (y, q) = (wide(d), wide(q));
        for rem in [Uint::ZERO, y - Uint::from(1), wide(x) % y] {
            let m = q * y + rem;
            let l = m.as_limbs();
            let half = |i: usize| core::array::from_fn(|j| l[i + j]);
            let z = divide((half(0), half(N)), d);
            assert_eq!(wide(z.quotient), q, "{m} / {y}");
            assert_eq!(wide(z.divisor), y << z.shift);
            assert_eq!(wide(z.rem), rem << z.shift, "{m} % {y}");
        }
    }
}

/// Roots next to squares, where an estimate needs its correction.
fn check_root<const N: usize, const B: usize, const L: usize>() {
    let mut state = 11 * N as u64;
    for i in 0..cases(400_000) {
        let mut next = || core::array::from_fn::<u64, N, _>(|_| limb(&mut state));
        let (x, y) = (next(), next());
        // Half of the roots keep all their bits, and many of those start
        // with ones, which makes the largest digits.
        let mut x = x;
        if i % 4 == 0 {
            x.iter_mut()
                .rev()
                .take(i / 4 % N)
                .for_each(|l| *l = u64::MAX);
        }
        let q = join::<N, B, L>((x, [0; N])) >> (i % 2 * (i % (64 * N)));
        let square = q * q;
        let one = Uint::from(1);
        for (m, want) in [
            (square, Some(q)),
            (square + q, Some(q)),
            (square + (q << 1), Some(q)),
            (square.saturating_sub(one), q.checked_sub(one)),
            (join::<N, B, L>((x, y)) >> (i % (128 * N)), None),
        ] {
            if m.is_zero() {
                continue;
            }
            let l = m.as_limbs();
            let half = |i: usize| core::array::from_fn(|j| l[i + j]);
            let input = (half(0), half(N));
            let z = join::<N, B, L>((root(input), [0; N]));
            if let Some(q) = want {
                assert_eq!(z, q, "{m}");
            }
            assert!(z * z <= m && m - z * z <= z << 1, "{m}");
            // Include every shift with room for the final estimate,
            // especially just below a square where it needs correction.
            if z.bit_len() <= 64 * N - 3 && (N == 1 || !super::is_zero(&input.1)) {
                let (a, r) = super::decimal_root(input);
                assert_eq!(join::<N, B, L>((a, [0; N])), z, "{m}");
                assert_eq!(join::<N, B, L>((r, [0; N])), m - z * z, "{m}");
            }
        }
    }
}

#[test]
fn short_square_roots() {
    for bits in 0..=32 {
        let q = (1u64 << bits) - 1;
        let square = q * q;
        for m in [square.saturating_sub(1), square, square + 1, square + 2 * q] {
            let r = m.isqrt();
            assert_eq!(super::square_root(m), (r * r == m).then_some(r), "{m}");
        }
    }
}

#[test]
fn roots_match_squares() {
    check_root::<1, 128, 2>();
    check_root::<2, 256, 4>();
    check_root::<3, 384, 6>();
    check_root::<4, 512, 8>();
    check_root::<8, 1024, 16>();
}

#[test]
fn native_quotient_and_wrapped_remainder() {
    const TOP: (u64, u64) = super::divide_word(u64::MAX, u64::MAX - 1, u64::MAX);
    assert_eq!(TOP, (u64::MAX, u64::MAX - 1));
    for d in [1, 3, 10, 1 << 53, (1 << 53) + 1, 1 << 63, u64::MAX] {
        for hi in [0, d / 2, d - 1] {
            for lo in [0, 1, u64::MAX / 2, u64::MAX] {
                let (q, r) = super::divide_word(lo, hi, d);
                let n = (hi as u128) << 64 | lo as u128;
                assert!(r < d);
                assert_eq!(q as u128 * d as u128 + r as u128, n);
            }
        }
    }
}

#[test]
fn long_division_matches_ruint() {
    check_divide::<1, 128, 2>();
    check_divide::<2, 256, 4>();
    check_divide::<3, 384, 6>();
    check_divide::<4, 512, 8>();
    check_divide::<8, 1024, 16>();
}

/// Every power that fits, with quotients that use all of the limbs.
fn check_power<const N: usize, const B: usize, const L: usize>() {
    let mut state = 3 * N as u64;
    let mut k = 0;
    while let Some(t) = Divisor::<N>::power(k) {
        for _ in 0..4_000 {
            let mut next = || core::array::from_fn::<u64, N, _>(|_| limb(&mut state));
            let wide = |a| join::<N, B, L>((a, [0; N]));
            let y = wide(t.power);
            assert_eq!(y, Uint::from(10).pow(Uint::from(k)));
            let (q, x) = (wide(next()), wide(next()));
            let mid = y >> 1;
            for rem in [
                Uint::ZERO,
                y - Uint::from(1),
                mid,
                mid.saturating_sub(Uint::from(1)),
                (mid + Uint::from(1)) % y,
                x % y,
            ] {
                let m = q * y + rem;
                let l = m.as_limbs();
                let half = |i: usize| core::array::from_fn(|j| l[i + j]);
                let z = divide_power((half(0), half(N)), &t);
                assert_eq!(super::divide_fixed_power((half(0), half(N)), &t), z);
                assert_eq!(wide(z.0), q, "{m} / 10^{k}");
                assert_eq!(wide(z.1), rem << t.shift, "{m} % 10^{k}");
            }
        }
        k += 1;
    }
    // One more digit than the largest value below 2^(64 N).
    assert_eq!(k, (64.0 * N as f64 * 2f64.log10()) as u32 + 1);
}

#[test]
fn powers_divide_like_ruint() {
    check_power::<1, 128, 2>();
    check_power::<2, 256, 4>();
    check_power::<4, 512, 8>();
}

/// Folding carries matters most when every limb is near its maximum.
fn check_low_digits<const N: usize, const B: usize>() {
    let (mut seed, ten) = (N as u64, Uint::<B, N>::from(10));
    let block = Uint::<B, N>::from(1_000_000_000_000_000_000u64);
    for i in 0..cases(100_000) {
        let len = i % N + 1;
        let a = core::array::from_fn(|j| match j {
            _ if j >= len => 0,
            _ if i % 5 == 0 => u64::MAX - u64::from(limb(&mut seed) as u8 / 64),
            _ => limb(&mut seed),
        });
        let m = Uint::<B, N>::from_limbs(a);
        assert_eq!(super::last_digit(&a), (m % ten).to::<u8>(), "{m}");
        let mut q = a;
        assert_eq!(super::cut18(&mut q, len), (m % block).to::<u64>(), "{m}");
        assert_eq!(Uint::from_limbs(q), m / block, "{m}");
    }
    assert_eq!(super::cut18(&mut [0; N], 0), 0);
}

#[test]
fn low_digits_match_ruint() {
    check_low_digits::<1, 64>();
    check_low_digits::<2, 128>();
    check_low_digits::<4, 256>();
    check_low_digits::<8, 512>();
}

#[test]
fn inverse_cuts_preserve_the_preferred_scale() {
    use ruint::aliases::U256;
    let ten = U256::from(10);
    let mut seed = 12345;
    for zeros in 0..=77 {
        let factor = ten.pow(U256::from(zeros));
        for _ in 0..64 {
            let m = U256::from_limbs(core::array::from_fn(|_| limb(&mut seed)));
            let mut m = m % (U256::MAX / factor) + U256::from(1);
            if m % ten == U256::ZERO {
                m -= U256::from(1);
            }
            let a = m * factor;
            for most in [0, 1, 15, 16, 17, 32, 64, 77, 100] {
                let k = most.min(zeros);
                let want = a / ten.pow(U256::from(k));
                assert_eq!(
                    super::strip_by_inverse(a.into_limbs(), most),
                    (want.into_limbs(), k)
                );
            }
        }
    }
    assert_eq!(
        super::strip_by_inverse([0; 4], i64::MAX),
        ([0; 4], i64::MAX)
    );
    assert_eq!(super::strip_by_inverse([1 << 63], 64), ([1 << 63], 0));
}

/// The inverse of one word at the ends of every seed interval.
#[test]
fn inverses() {
    for i in 0..1u64 << 16 {
        let base = 1 << 63 | i << 47;
        for d in [
            base,
            base + 1,
            base | ((1 << 47) - 1),
            base | i,
            base + 0x5555_5555,
        ] {
            assert_eq!(super::inverse(d), (u128::MAX / d as u128) as u64);
        }
    }
}

/// Longer cuts, whose divisor and remainder can fill both halves.
fn check_far<const N: usize, const B: usize, const L: usize, const T: usize, const C: usize>(
    first: usize,
    p: usize,
) {
    let tens = powers::<N, T>();
    let cuts = far::<N, C>(p, first, &tens);
    let ten = Uint::<B, L>::from(10);
    let mut state = N as u64;
    for _ in 0..cases(20_000) {
        let mut next = || core::array::from_fn::<u64, N, _>(|_| limb(&mut state));
        let x = join::<N, B, L>((next(), next()));
        for (i, t) in cuts.iter().enumerate() {
            let k = first + i;
            let d = ten.pow(Uint::from(k));
            let bound = ten.pow(Uint::from(2 * p));
            let bound = bound.min(d * ten.pow(Uint::from(p.min(2 * p - k))));
            let (q, _) = (x % bound).div_rem(d);
            for m in [
                bound - Uint::from(1),
                q * d,
                q * d + d - Uint::from(1),
                x % bound,
            ] {
                let l = m.as_limbs();
                let half = |i: usize| core::array::from_fn(|j| l[i + j]);
                let (q, r) = split_far((half(0), half(N)), t, &tens[k]);
                let (u, v) = m.div_rem(d);
                assert_eq!(join::<N, B, L>((q, [0; N])), u, "{m} / 10^{k}");
                assert_eq!(join::<N, B, L>(r), v, "{m} % 10^{k}");
            }
        }
    }
}

/// The first cut is the smallest precision that shares the limb count.
#[test]
fn far_cuts_match_ruint() {
    check_far::<1, 128, 2, 36, 25>(7, 16);
    check_far::<2, 256, 4, 72, 43>(25, 34);
    check_far::<4, 512, 8, 144, 70>(70, 70);
}

/// The largest cut is P + 2, for the precision that each width carries.
#[test]
fn arithmetic_matches_ruint() {
    check::<1, 128, 2, 36, 19>(16);
    check::<2, 256, 4, 72, 37>(34);
}

#[test]
fn wide_arithmetic_matches_ruint() {
    check::<4, 512, 8, 144, 73>(70);
}

/// Powers of ten around lengths whose digit estimate is close, through
/// sixteen limbs.
#[test]
fn digits_of_long_powers() {
    static POWERS: [([u64; 8], [u64; 8]); 309] = powers();
    for (k, &power) in POWERS.iter().enumerate() {
        // The last power is the exclusive upper bound. Its predecessor
        // exercises the full 1,024-bit width.
        if k + 1 < POWERS.len() {
            assert_eq!(digits(power, &POWERS), k + 1);
        }
        let below = sub_pair(power, &(word(1), [0; 8])).0;
        assert_eq!(digits(below, &POWERS), k);
    }
}
