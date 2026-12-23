use core::cmp::Ordering;
use num_bigint::BigUint;
use num_integer::Integer;
use num_traits::ToPrimitive;

// Keep the common case entirely on the stack. Large always exceeds u128::MAX.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Coeff {
    Small(u128),
    Large(BigUint),
}
use Coeff::*;

const POW10: [u128; 39] = {
    let mut p = [1; 39];
    let mut i = 1;
    while i < 39 {
        p[i] = p[i - 1] * 10;
        i += 1;
    }
    p
};
pub(crate) fn ten(n: usize) -> BigUint {
    if n < 39 {
        return POW10[n].into();
    }
    // Avoid repeated general-purpose exponentiation by squaring for 2^n.
    BigUint::from(5u8).pow(n as u32) << n
}

impl From<BigUint> for Coeff {
    fn from(n: BigUint) -> Self {
        match n.to_u128() {
            Some(v) => Small(v),
            None => Large(n),
        }
    }
}
impl Ord for Coeff {
    fn cmp(&self, b: &Self) -> Ordering {
        match (self, b) {
            (Small(x), Small(y)) => x.cmp(y),
            (Large(x), Large(y)) => x.cmp(y),
            (Small(_), _) => Ordering::Less,
            _ => Ordering::Greater,
        }
    }
}
impl PartialOrd for Coeff {
    fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
        Some(self.cmp(b))
    }
}
impl Coeff {
    pub fn big(&self) -> BigUint {
        match self {
            Small(v) => (*v).into(),
            Large(v) => v.clone(),
        }
    }
    pub fn digits(&self) -> usize {
        match self {
            Small(0) => 1,
            Small(v) => v.ilog10() as usize + 1,
            Large(v) => {
                // floor(log10(2) * 2^48). The estimate for the top bit is at most one digit low.
                let d = (((v.bits() - 1) as u128 * 84732411018727) >> 48) as usize + 1;
                d + usize::from(v >= &ten(d))
            }
        }
    }
    pub fn odd(&self) -> bool {
        match self {
            Small(n) => n & 1 == 1,
            Large(n) => n.bit(0),
        }
    }
    pub fn last(&self) -> u8 {
        match self {
            Small(n) => (n % 10) as u8,
            Large(n) => (n % 10u8).to_u8().unwrap_or(0),
        }
    }
    pub fn scale(&self, n: usize) -> Self {
        if n == 0 || *self == Small(0) {
            return self.clone();
        }
        if let Small(x) = self {
            if let Some(z) = POW10.get(n).and_then(|k| x.checked_mul(*k)) {
                return Small(z);
            }
        }
        (self.big() * ten(n)).into()
    }
    pub fn add(&self, b: &Self) -> Self {
        if let (Small(x), Small(y)) = (self, b) {
            if let Some(z) = x.checked_add(*y) {
                return Small(z);
            }
        }
        (self.big() + b.big()).into()
    }
    pub fn sub(&self, b: &Self) -> Self {
        if let (Small(x), Small(y)) = (self, b) {
            return Small(x - y);
        }
        (self.big() - b.big()).into()
    }
    pub fn mul(&self, b: &Self) -> Self {
        if let (Small(x), Small(y)) = (self, b) {
            if let Some(z) = x.checked_mul(*y) {
                return Small(z);
            }
        }
        (self.big() * b.big()).into()
    }
    // Generate the quotient in chunks when multiplying by 10^n would
    // overflow u128. Each remainder is strictly smaller than the divisor.
    pub fn scaled_div(&self, b: &Self, n: usize) -> (Self, Self) {
        if let (Small(a), Small(d)) = (self, b) {
            if let Some(v) = POW10.get(n).and_then(|k| a.checked_mul(*k)) {
                return (Small(v / d), Small(v % d));
            }
            if n <= 76 && *d < POW10[37] {
                let block = 38 - b.digits();
                let (mut q, mut r) = (*a / d, *a % d);
                let mut left = n;
                while left > 0 {
                    let step = left.min(block);
                    let k = POW10[step];
                    let Some(v) = r.checked_mul(k) else { break };
                    let Some(next) = q.checked_mul(k).and_then(|x| x.checked_add(v / d)) else {
                        break;
                    };
                    q = next;
                    r = v % d;
                    left -= step;
                }
                if left == 0 {
                    return (Small(q), Small(r));
                }
            }
        }
        self.scale(n).div_rem(b)
    }
    pub fn div_rem(&self, b: &Self) -> (Self, Self) {
        if let (Small(x), Small(y)) = (self, b) {
            return (Small(x / y), Small(x % y));
        }
        let (q, r) = self.big().div_rem(&b.big());
        (q.into(), r.into())
    }
    // Remove decimal places, retaining just enough information to round once.
    pub fn discard(&self, n: i64, sticky: bool) -> (Self, bool, Ordering) {
        self.discard_known(n, sticky, self.digits() as i64)
    }
    pub fn discard_known(&self, n: i64, sticky: bool, digits: i64) -> (Self, bool, Ordering) {
        if n == 0 {
            return (self.clone(), sticky, Ordering::Less);
        }
        if n > digits {
            return (Small(0), sticky || *self != Small(0), Ordering::Less);
        }
        let (q, nonzero, half) = match self {
            Small(x) if n < 39 => {
                let d = POW10[n as usize];
                let r = x % d;
                (Small(x / d), r != 0, r.cmp(&(d / 2)))
            }
            _ => {
                let d = ten(n as usize);
                let (q, r) = self.big().div_rem(&d);
                (q.into(), r != BigUint::ZERO, (r << 1usize).cmp(&d))
            }
        };
        (q, nonzero || sticky, half.then(sticky.cmp(&false)))
    }
    pub fn strip(&mut self, limit: usize) -> usize {
        if *self == Small(0) {
            return 0;
        }
        match self {
            Small(n) => {
                let mut i = 0;
                while i < limit && *n % 10 == 0 {
                    *n /= 10;
                    i += 1
                }
                i
            }
            Large(n) => {
                let mut i = 0;
                // Test blocks from largest to smallest for long runs of trailing zeros.
                let max = limit.min(n.trailing_zeros().unwrap_or(0) as usize);
                if max != 0 {
                    for bit in (0..=max.ilog2()).rev() {
                        let k = 1usize << bit;
                        if k + i > max {
                            continue;
                        }
                        let (q, r) = n.div_rem(&ten(k));
                        if r == BigUint::ZERO {
                            *n = q;
                            i += k
                        }
                    }
                }
                if let Some(v) = n.to_u128() {
                    *self = Small(v)
                }
                i
            }
        }
    }
}
