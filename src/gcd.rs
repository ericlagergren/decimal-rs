//! Greatest common divisors of native unsigned integers.

/// Generate one loop for each word size. Both operands stay odd. A step
/// replaces the larger by the difference without its factors of two, which
/// clears at least one bit. Neither the order nor the borrow needs a branch.
macro_rules! step {
    ($a:ident, $b:ident, $t:ty) => {{
        let (d, less) = $a.overflowing_sub($b);
        let mask = (0 as $t).wrapping_sub(less as $t);
        // Trailing zeros do not depend on the sign.
        $b = $b.wrapping_add(d & mask);
        $a = (d ^ mask).wrapping_sub(mask) >> d.trailing_zeros();
    }};
}

/// Greatest common divisor, where gcd(n, 0) = n.
const fn words(mut a: u64, mut b: u64) -> u64 {
    if a == 0 || b == 0 {
        return a | b;
    }
    let twos = (a | b).trailing_zeros();
    a >>= a.trailing_zeros();
    b >>= b.trailing_zeros();
    while a != b {
        step!(a, b, u64);
    }
    a << twos
}

/// Greatest common divisor, where gcd(n, 0) = n. Once one operand fits a
/// word, a single remainder brings the other one below it.
pub(crate) const fn gcd(mut a: u128, mut b: u128) -> u128 {
    const WORD: u128 = u64::MAX as u128;
    if a == 0 || b == 0 {
        return a | b;
    }
    if a | b <= WORD {
        return words(a as u64, b as u64) as u128;
    }
    if a <= WORD {
        return words((b % a) as u64, a as u64) as u128;
    }
    if b <= WORD {
        return words((a % b) as u64, b as u64) as u128;
    }
    let twos = (a | b).trailing_zeros();
    a >>= a.trailing_zeros();
    b >>= b.trailing_zeros();
    while a != b {
        // The step leaves the smaller operand in b.
        if b <= WORD {
            return (words((a % b) as u64, b as u64) as u128) << twos;
        }
        step!(a, b, u128);
    }
    a << twos
}

#[cfg(test)]
mod tests {
    use super::gcd;

    /// Euclid's algorithm by definition.
    fn euclid(mut a: u128, mut b: u128) -> u128 {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a
    }

    fn check(a: u128, b: u128) {
        let g = euclid(a, b);
        assert_eq!(gcd(a, b), g, "{a} {b}");
        assert_eq!(gcd(b, a), g, "{b} {a}");
    }

    #[test]
    fn small_pairs() {
        for a in 0..256 {
            for b in 0..=a {
                check(a, b);
            }
        }
    }

    #[test]
    fn evaluates_in_const() {
        const G: u128 = gcd(10u128.pow(38), 6 << 100);
        assert_eq!(G, 1 << 38);
    }

    /// Operands next to every power of two, and every power of ten.
    #[test]
    fn boundaries() {
        let mut edges = vec![0, u128::MAX];
        for i in 0..128 {
            let x = 1u128 << i;
            edges.extend([x - 1, x, x | 1]);
        }
        edges.extend((0..=38).map(|i| 10u128.pow(i)));
        for &a in &edges {
            for &b in &edges {
                check(a, b);
            }
        }
        // Consecutive Fibonacci numbers need the most Euclidean steps.
        let (mut a, mut b) = (1u128, 1u128);
        while let Some(c) = a.checked_add(b) {
            check(b, c);
            (a, b) = (b, c);
        }
    }

    /// Every pair of lengths, with and without a planted common factor.
    #[test]
    fn random_lengths() {
        let mut state = 0x9e37_79b9_7f4a_7c15_f39c_c060_5ced_c834u128;
        let mut next = |shift: u32| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state >> shift
        };
        for i in 0..128 {
            for j in 0..128 {
                check(next(i), next(j));
                let k = i.min(j) / 2 + 64;
                let g = next(k);
                check(g * next(128 - k + i / 2), g * next(128 - k + j / 2));
            }
        }
    }
}
