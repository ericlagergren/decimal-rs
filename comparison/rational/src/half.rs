//! Experimental recursive half-GCD. Keep it in the comparison crate
//! until both native runners justify a production crossover.
use decimal::{BigInt as I, BigUint as U};
use num_integer::Integer;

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

/// Reduce the upper half, apply its matrix to the full inputs, bridge
/// the halves with an exact quotient, then recurse on a shorter prefix.
/// Uncertain prefixes can end a reduction early.
fn half(a: &U, b: &U) -> Matrix {
    let n = a.bits();
    let m = n.div_ceil(2);
    if b.bits() <= m {
        return Matrix::identity();
    }
    if n <= 64 {
        let (mut x, mut y) = (
            a.iter_u64_digits().next().unwrap_or(0),
            b.iter_u64_digits().next().unwrap_or(0),
        );
        let (mut u, mut v, mut w, mut z) = (1i128, 0i128, 0i128, 1i128);
        while y >> m != 0 {
            let q = (x / y) as i128;
            (x, y) = (y, x % y);
            (u, v, w, z) = (w, z, u - q * w, v - q * z);
        }
        return Matrix(u.into(), v.into(), w.into(), z.into());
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
