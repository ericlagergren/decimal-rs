//! Experimental recursive half-GCD. Keep it in the comparison crate
//! until both native runners justify a production crossover.
use decimal::{BigInt as I, BigUint as U};
use num_integer::Integer;

use super::lehmer;

/// Each row maps the original column to one of the two residuals.
struct Matrix(I, I, I, I);

impl Matrix {
    fn identity() -> Self {
        Self(1.into(), 0.into(), 0.into(), 1.into())
    }

    fn apply(&self, a: &U, b: &U) -> (I, I) {
        let (x, y) = (I::from(a.clone()), I::from(b.clone()));
        (&self.0 * &x + &self.1 * &y, &self.2 * &x + &self.3 * &y)
    }

    fn compose(self, r: Self) -> Self {
        Self(
            &self.0 * &r.0 + &self.1 * &r.2,
            &self.0 * &r.1 + &self.1 * &r.3,
            &self.2 * &r.0 + &self.3 * &r.2,
            &self.2 * &r.1 + &self.3 * &r.3,
        )
    }

    fn step(self, q: I) -> Self {
        let x = self.0 - &q * &self.2;
        let y = self.1 - q * &self.3;
        Self(self.2, self.3, x, y)
    }
}

/// Compose one column of the absolute matrix with a Lehmer block.
/// The alternating signs make both terms in each entry add in magnitude.
fn column(x: &mut Vec<u64>, y: &mut Vec<u64>, f: lehmer::Row, s: lehmer::Row) {
    let limb = |a: i128| u128::from(u64::try_from(a.unsigned_abs()).unwrap());
    let (u, v, w, z) = (limb(f.0), limb(f.1), limb(s.0), limb(s.1));
    let (mut c, mut d) = (0u128, 0u128);
    for (a, b) in x.iter_mut().zip(y.iter_mut()) {
        let l = u * *a as u128 + v * *b as u128 + c;
        let r = w * *a as u128 + z * *b as u128 + d;
        *a = l as u64;
        *b = r as u64;
        c = l >> 64;
        d = r >> 64;
    }
    if c | d != 0 {
        x.push(c as u64);
        y.push(d as u64);
    }
}

/// Stop at the midpoint or the first uncertain prediction. The parent
/// can bridge an incomplete reduction by one exact Euclidean step.
fn leaf(a: &U, b: &U, m: u64) -> Matrix {
    let (mut x, mut y) = (a.to_u64_digits(), b.to_u64_digits());
    let (mut u, mut v, mut w, mut z) = (vec![1], vec![0], vec![0], vec![1]);
    let mut reverse = false;
    loop {
        if x.len() < y.len() || (x.len() == y.len() && x.iter().rev().lt(y.iter().rev())) {
            core::mem::swap(&mut x, &mut y);
            core::mem::swap(&mut u, &mut w);
            core::mem::swap(&mut v, &mut z);
            reverse = !reverse;
        }
        if y.is_empty() || 64 * y.len() as u64 - y.last().unwrap().leading_zeros() as u64 <= m {
            break;
        }
        let shift = x.last().unwrap().leading_zeros();
        let (f, s) = lehmer::batch(
            lehmer::prefix(&x, x.len(), shift),
            lehmer::prefix(&y, x.len(), shift),
        );
        if f.1 == 0 {
            break;
        }
        lehmer::apply(&mut x, &mut y, f, s);
        column(&mut u, &mut w, f, s);
        column(&mut v, &mut z, f, s);
        reverse ^= f.1 > 0;
    }
    let signed = |x: &[u64], negative: bool| {
        let n = I::from(lehmer::pack(x));
        if negative { -n } else { n }
    };
    Matrix(
        signed(&u, reverse),
        signed(&v, !reverse),
        signed(&w, !reverse),
        signed(&z, reverse),
    )
}

/// Reduce the upper half, apply its matrix to the full inputs, bridge
/// the halves with an exact quotient, then recurse on a shorter prefix.
/// Uncertain prefixes can end a reduction early.
fn half(a: &U, b: &U) -> Matrix {
    let n = a.bits();
    let m = n.div_ceil(2);
    if b.bits() <= m {
        return Matrix::identity();
    }
    if n <= 8192 {
        return leaf(a, b, m);
    }
    let r = half(&(a >> m), &(b >> m));
    let (c, d) = r.apply(a, b);
    if d <= I::ZERO || c < d || d.bits() <= m {
        return r;
    }
    let (q, e) = c.div_rem(&d);
    let s = r.step(q);
    if e.bits() <= m {
        return s;
    }
    let k = (m - (d.bits() - m).min(m)).max(1);
    if d.bits() - k >= n {
        return s;
    }
    half(&(d.magnitude() >> k), &(e.magnitude() >> k)).compose(s)
}

/// Even if a transform produces a negative residual, taking its absolute
/// value preserves common divisors. Require a strict size reduction.
pub fn gcd(a: &U, b: &U) -> U {
    let (mut x, mut y) = (a.clone(), b.clone());
    loop {
        if x < y {
            core::mem::swap(&mut x, &mut y);
        }
        if x.bits() <= 2048 || y.bits() <= x.bits().div_ceil(2) {
            return super::lehmer::gcd(&x, &y);
        }
        let (u, v) = half(&x, &y).apply(&x, &y);
        if u.bits().max(v.bits()) >= x.bits() {
            return super::lehmer::gcd(&x, &y);
        }
        (x, y) = (u.into_parts().1, v.into_parts().1);
    }
}

#[cfg(test)]
mod tests {
    use super::{I, Integer, U, gcd, half};

    #[test]
    fn alternating_leaf_products() {
        let mut seed = 123u64;
        let mut random = |n| {
            U::new(
                (0..n)
                    .map(|_| {
                        seed ^= seed << 13;
                        seed ^= seed >> 7;
                        seed ^= seed << 17;
                        seed as u32
                    })
                    .collect(),
            )
        };
        for n in [3, 4, 5, 63, 64, 65, 127, 128, 129, 255, 256, 257, 512] {
            for _ in 0..4 {
                let (mut a, mut b) = (random(n), random(n));
                if a < b {
                    core::mem::swap(&mut a, &mut b);
                }
                let r = half(&a, &b);
                assert_eq!((&r.0 * &r.3 - &r.1 * &r.2).magnitude(), &U::from(1u8));
                let (x, y) = r.apply(&a, &b);
                let expected = a.gcd(&b);
                assert_eq!(x.magnitude().gcd(y.magnitude()), expected);
                assert_eq!(gcd(&a, &b), expected);
            }
        }
    }

    #[test]
    fn recursive_transforms() {
        for n in [63usize, 64, 65, 127, 128, 129, 2047, 2048, 2049, 4096, 8193] {
            let a = (U::from(1u8) << n) - 1u8;
            for b in [
                &a - 1u8,
                &a / 3u8,
                &a >> 89usize,
                a.clone(),
                U::ZERO,
                U::from(7u8).pow((n / 3) as u32),
            ] {
                let r = half(&a, &b);
                assert_eq!(
                    (&r.0 * &r.3 - &r.1 * &r.2).magnitude(),
                    I::from(1).magnitude()
                );
                assert_eq!(gcd(&b, &a), a.gcd(&b));
            }
        }
    }
}
