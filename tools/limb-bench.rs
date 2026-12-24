//! Focused public API comparison against the immediate PR parent. Widths count 19-digit words.
use std::{hint::black_box, time::Instant};

use decimal::Decimal;

// On the parent, obtain the low decimal word through its public binary API.
// On the candidate the inherent coefficient_limbs method takes precedence.
#[allow(dead_code)]
trait BinaryLow {
    fn coefficient_limbs(&self) -> [u64; 1];
}
impl BinaryLow for Decimal {
    fn coefficient_limbs(&self) -> [u64; 1] {
        [(self.coefficient() % 10_000_000_000_000_000_000u64)
            .try_into()
            .unwrap()]
    }
}

fn text(n: usize, s: &mut u64) -> String {
    (0..19 * n)
        .map(|_| {
            *s ^= *s << 13;
            *s ^= *s >> 7;
            *s ^= *s << 17;
            char::from(b'1' + (*s % 9) as u8)
        })
        .collect()
}

fn timed<T>(n: usize, mut f: impl FnMut() -> T) -> (T, f64) {
    let result = black_box(f());
    let start = Instant::now();
    for _ in 0..n {
        let _ = black_box(f());
    }
    (result, start.elapsed().as_nanos() as f64 / n as f64)
}

fn fingerprint(x: &Decimal) -> u64 {
    x.coefficient().iter_u64_digits().fold(
        x.exponent() as u64 ^ x.is_sign_negative() as u64,
        |h, v| {
            h.rotate_left(17)
                .wrapping_add(v)
                .wrapping_mul(0x9e3779b97f4a7c15)
        },
    )
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mut seed = args[2].parse().unwrap();
    for n in [2usize, 3, 16, 32, 33, 64, 128, 512, 2048, 8192] {
        let x: Decimal = text(n, &mut seed).parse().unwrap();
        let binary = x.coefficient();
        let (v, t) = timed((20000 / n).clamp(8, 512), || {
            black_box(&x).coefficient_limbs().as_slice()[0]
        });
        assert_eq!(v, BinaryLow::coefficient_limbs(&x)[0]);
        println!("low_word,{n},0,{t:.3},{v}");
        let reps = (12000 / n / n).clamp(1, 128);
        let (v, t) = timed(reps, || {
            Decimal::from_parts(false, black_box(&binary).clone(), 0).unwrap()
        });
        assert_eq!(x, v);
        println!("from_parts,{n},0,{t:.3},{:x}", fingerprint(&v));
        let (v, t) = timed(reps, || black_box(&x).coefficient());
        assert_eq!(v, binary);
        println!("coefficient,{n},0,{t:.3},{}", v.bits());
    }
}
