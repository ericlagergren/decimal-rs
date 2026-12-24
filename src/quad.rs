//! Arithmetic on coefficients of at most 70 digits in four limbs.
//!
//! These functions put the kernels and tables of the 256-bit interchange
//! formats behind [`Context`], whose precision is chosen at runtime. An
//! exact sum, product or scaled dividend has at most 143 digits and fits
//! eight limbs, so that only the rounded coefficient can need the heap.
//!
//! None stands for an operand or a precision that is too long, for a zero
//! operand and for a result next to the exponent limits. The callers then
//! use the general path, which gives the same results and flags.
#![expect(
    clippy::indexing_slicing,
    reason = "each table index is bounded by the digit counts, as documented at its use"
)]

use core::cmp::Ordering;

use num_bigint::BigUint;

use crate::{
    Context, Decimal, Rounding, Status,
    coeff::Coeff::{self, Large, Small},
    interchange::quad::{CUT, FAR, FIRST, TEN, increments},
    limbs::{self, accumulate, digits, is_zero, less, mul_wide, split, split_far, unscale},
};

/// A coefficient of at most 70 digits.
type Quad = [u64; 4];
/// Low and high halves of an exact intermediate.
type Pair = (Quad, Quad);

/// Longest coefficient.
const LONGEST: usize = 70;
/// Longest intermediate. [`digits`] compares it with the next power, which
/// must be in [`TEN`].
const EXACT: usize = 2 * LONGEST + 2;
const _: () = assert!(TEN.len() >= EXACT + 2);

/// Convert limbs, least significant first.
fn integer(m: &Pair) -> BigUint {
    let (mut words, mut i) = ([0; 16], 0);
    for limb in m.0.iter().chain(&m.1) {
        words[i] = *limb as u32;
        words[i + 1] = (limb >> 32) as u32;
        i += 2;
    }
    // Leave out the zeros above short values.
    let used = if is_zero(&m.1) { 8 } else { 16 };
    BigUint::from_slice(&words[..used])
}

/// Store a magnitude inline if it fits.
#[inline]
fn store(m: &Pair) -> Coeff {
    let [a, b, c, d] = m.0;
    if c | d == 0 && is_zero(&m.1) {
        Small(u128::from(b) << 64 | u128::from(a))
    } else {
        let mut words = [0; 8];
        words[..4].copy_from_slice(&m.0);
        words[4..].copy_from_slice(&m.1);
        crate::coeff::leaf(&words)
    }
}

/// Read a magnitude of at most 512 bits.
#[inline]
fn load(words: &[u64]) -> Option<Pair> {
    if words.len() > 9 {
        return None;
    }
    let mut m = ([0; 4], [0; 4]);
    for &word in words.iter().rev() {
        let (lo, carry) = limbs::scale(m.0, crate::DecimalUint::RADIX, word);
        let (hi, overflow) = limbs::scale(m.1, crate::DecimalUint::RADIX, carry);
        if overflow != 0 {
            return None;
        }
        m = (lo, hi);
    }
    Some(m)
}

/// Compute 10^n for an exponent in the table.
pub(crate) fn ten(n: usize) -> Option<BigUint> {
    TEN.get(n).map(integer)
}

/// Drop between one and 139 places, leaving at most 70 digits. Return the
/// quotient, whether the discarded part is nonzero, and its order relative
/// to one half.
#[inline]
fn cut(m: Pair, places: usize) -> (Quad, bool, Ordering) {
    let divisor = &TEN[places];
    let (q, rem) = if let Some(t) = CUT.get(places) {
        let (q, rem) = split(m, t);
        (q, (rem, [0; 4]))
    } else {
        split_far(m, &FAR[places - FIRST], divisor)
    };
    if is_zero(&rem.0) && is_zero(&rem.1) {
        return (q, false, Ordering::Less);
    }
    let (lo, carry) = limbs::double(rem.0, false);
    let twice = (lo, limbs::double(rem.1, carry).0);
    let side = if less(twice, divisor) {
        Ordering::Less
    } else if twice == *divisor {
        Ordering::Equal
    } else {
        Ordering::Greater
    };
    (q, true, side)
}

/// Remove at most the given number of trailing zeros and return the count.
fn strip(q: &mut Quad, limit: usize) -> usize {
    let mut count = 0;
    // Each decimal zero needs a factor of two, which rules out most values.
    let mut take = |step: usize| {
        let Some(low) = q.iter().position(|&x| x != 0) else {
            return false;
        };
        let twos = 64 * low + q[low].trailing_zeros() as usize;
        if step > twos || step > limit - count {
            return false;
        }
        let (z, rem) = unscale(*q, limbs::TEN[step], 0);
        if rem == 0 {
            *q = z;
            count += step;
        }
        rem == 0
    };
    while take(16) {}
    for step in [8, 4, 2, 1] {
        take(step);
    }
    count
}

impl Coeff {
    /// Limbs of a coefficient of at most 70 digits.
    #[cfg_attr(not(debug_assertions), inline(always))]
    fn quad(&self) -> Option<Quad> {
        match self {
            Small(n) => Some([*n as u64, (n >> 64) as u64, 0, 0]),
            // Four decimal words cover up to 76 digits.
            Large(n) if n.len() > 4 => None,
            Large(n) => {
                let m = load(n)?;
                less(m, &TEN[LONGEST]).then_some(m.0)
            }
        }
    }

    /// Multiply by a power of ten in limbs.
    pub(crate) fn scale_limbs(&self, n: usize) -> Option<Self> {
        if n > EXACT - LONGEST {
            return None;
        }
        Some(store(&mul_wide(self.quad()?, &TEN[n])))
    }

    /// As [`Self::discard_known`] without a sticky digit, in limbs.
    pub(crate) fn cut_limbs(&self, places: usize, len: usize) -> Option<(Self, bool, Ordering)> {
        if places == 0 || places >= 2 * LONGEST || len > EXACT || len > places + LONGEST {
            return None;
        }
        let m = match self {
            Small(_) => (self.quad()?, [0; 4]),
            Large(n) => load(n)?,
        };
        let (q, lost, side) = cut(m, places);
        Some((store(&(q, [0; 4])), lost, side))
    }
}

/// A nonzero exact operand of at most 140 digits.
struct Term {
    /// Sign.
    neg: bool,
    /// Exponent.
    exp: i64,
    /// Magnitude.
    m: Pair,
}

impl Term {
    /// Read a finite number.
    #[cfg_attr(not(debug_assertions), inline(always))]
    fn new(x: &Decimal) -> Option<Self> {
        let m = x.coeff.quad()?;
        (!is_zero(&m)).then_some(Self {
            neg: x.neg,
            exp: x.exp,
            m: (m, [0; 4]),
        })
    }

    /// Multiply finite numbers exactly.
    #[cfg_attr(not(debug_assertions), inline(always))]
    fn product(x: &Decimal, y: &Decimal) -> Option<Self> {
        let (a, b) = (Self::new(x)?, Self::new(y)?);
        Some(Self {
            neg: a.neg ^ b.neg,
            exp: a.exp + b.exp,
            m: limbs::mul(a.m.0, b.m.0),
        })
    }
}

impl Context {
    /// Whether every rounded coefficient fits four limbs.
    #[inline]
    const fn short(&self) -> bool {
        self.p <= LONGEST && !self.exact
    }

    /// Round a nonzero magnitude of at most 143 digits. A sticky tail
    /// requires more digits than the precision.
    #[inline]
    fn seal(&mut self, neg: bool, m: Pair, exp: i64, sticky: bool) -> Option<Decimal> {
        let len = digits(m, TEN);
        let places = len.saturating_sub(self.p);
        let adjusted = exp + len as i64 - 1;
        let mut exp = exp + places as i64;
        // Leave subnormal results, overflow and clamping to the general
        // path. A carry can still add one to both exponents.
        if adjusted < self.emin
            || adjusted >= self.emax
            || exp >= self.etop()
            || places >= 2 * LONGEST
            || (sticky && places == 0)
        {
            return None;
        }
        let mut q = m.0;
        if places > 0 {
            let (z, lost, side) = cut(m, places);
            q = z;
            self.flags |= Status::ROUNDED;
            if lost || sticky {
                self.flags |= Status::INEXACT;
                // A tail below the last digit breaks a tie.
                let tie = side == Ordering::Equal && !sticky;
                let up = increments(neg, &q, side == Ordering::Less, tie, self.rounding);
                q = limbs::add(q, [0; 4], up).0;
                if q == TEN[self.p].0 {
                    q = TEN[self.p - 1].0;
                    exp += 1;
                }
            }
        }
        Some(Decimal::raw(neg, store(&(q, [0; 4])), exp))
    }

    /// Add two nonzero numbers and round once.
    #[inline]
    fn combine(&mut self, x: Term, y: Term) -> Option<Decimal> {
        // u has the larger exponent.
        let (u, mut v) = if x.exp >= y.exp { (x, y) } else { (y, x) };
        let mut m = u.m;
        if u.exp > v.exp {
            let len = digits(m, TEN) as i64;
            let top = u.exp + len - 1;
            // Two places below the last significant digit, the other
            // operand only contributes its sign, as in the general path.
            let guard = u.exp.min(top - self.p as i64 - 1) - 1;
            if v.exp < guard && v.exp + (digits(v.m, TEN) as i64) - 1 < guard {
                v.m = (limbs::word(1), [0; 4]);
                v.exp = guard;
            }
            let gap = u.exp - v.exp;
            if len + gap > EXACT as i64 {
                return None;
            }
            m = if gap <= 19 {
                let (lo, c) = limbs::scale(m.0, limbs::TEN[gap as usize], 0);
                (lo, limbs::scale(m.1, limbs::TEN[gap as usize], c).0)
            } else if is_zero(&m.1) {
                mul_wide(m.0, &TEN[gap as usize])
            } else {
                // More than 77 digits leave at most 65 for the power.
                mul_wide(TEN[gap as usize].0, &m)
            };
        }
        let (lo, hi, negative) = accumulate(m, v.m, u.neg != v.neg);
        if is_zero(&lo) && is_zero(&hi) {
            let zero = Decimal::raw(self.rounding == Rounding::Floor, Small(0), v.exp);
            return Some(self.finish(zero, false));
        }
        self.seal(u.neg != negative, (lo, hi), v.exp, false)
    }

    /// Add finite numbers, taking the sign of y as given.
    pub(crate) fn sum_limbs(&mut self, x: &Decimal, y: &Decimal, neg: bool) -> Option<Decimal> {
        if !self.short() {
            return None;
        }
        let y = Term {
            neg,
            ..Term::new(y)?
        };
        self.combine(Term::new(x)?, y)
    }

    /// Compute a × b + c for finite numbers with a single rounding.
    pub(crate) fn fused_limbs(&mut self, a: &Decimal, b: &Decimal, c: &Decimal) -> Option<Decimal> {
        if !self.short() {
            return None;
        }
        self.combine(Term::product(a, b)?, Term::new(c)?)
    }

    /// Compute a × b + c × d or a × b - c × d for finite numbers with a
    /// single rounding.
    pub(crate) fn products_limbs(
        &mut self,
        [a, b, c, d]: [&Decimal; 4],
        subtract: bool,
    ) -> Option<Decimal> {
        if !self.short() {
            return None;
        }
        let mut y = Term::product(c, d)?;
        y.neg ^= subtract;
        self.combine(Term::product(a, b)?, y)
    }

    /// Multiply finite numbers.
    pub(crate) fn product_limbs(&mut self, x: &Decimal, y: &Decimal) -> Option<Decimal> {
        if !self.short() {
            return None;
        }
        if let (Small(a), Small(b)) = (&x.coeff, &y.coeff)
            && self.p <= 34
            && let Some(z) = self.product_pair(x.neg ^ y.neg, *a, *b, x.exp + y.exp)
        {
            return Some(z);
        }
        let z = Term::product(x, y)?;
        self.seal(z.neg, z.m, z.exp, false)
    }

    /// Square root of a positive number, with a guard digit.
    pub(crate) fn root_limbs(&mut self, x: &Decimal, r: Rounding) -> Option<Decimal> {
        if !self.short() {
            return None;
        }
        let a = x.coeff.quad()?;
        let odd = x.exp.rem_euclid(2);
        let len = digits((a, [0; 4]), TEN) as i64;
        // A radicand of 2p + 1 or 2p + 2 digits has a root of p + 1.
        let need = 2 * (self.p as i64 + 1) - len;
        let shift = need - (need + odd) % 2;
        let shift = if shift < odd { return None } else { shift };
        let m = mul_wide(a, &TEN[shift as usize]);
        let mut q = if is_zero(&m.1) {
            let [u, v] = limbs::root(([m.0[0], m.0[1]], [m.0[2], m.0[3]]));
            [u, v, 0, 0]
        } else {
            limbs::root(m)
        };
        let rem = limbs::sub(m.0, limbs::mul_low(q, q), false).0;
        let sticky = !is_zero(&rem);
        let mut exp = (x.exp - shift) / 2;
        if !sticky {
            let ideal = x.exp.div_euclid(2);
            let (z, zeros) = limbs::strip_by_inverse(q, ideal - exp);
            q = z;
            exp += zeros;
        }
        let mode = core::mem::replace(&mut self.rounding, r);
        let z = self.seal(false, (q, [0; 4]), exp, sticky);
        self.rounding = mode;
        z
    }

    /// Round the product of two inline coefficients in two limbs.
    #[inline]
    fn product_pair(&mut self, neg: bool, a: u128, b: u128, exp: i64) -> Option<Decimal> {
        use crate::interchange::double::{CUT, TEN};
        let m = limbs::mul::<2>(limbs::unpair(a), limbs::unpair(b));
        if is_zero(&m.1) {
            return None;
        }
        let len = digits(m, TEN);
        let places = len - self.p;
        if places >= CUT.len() {
            return None;
        }
        let adjusted = exp + len as i64 - 1;
        let mut exp = exp + places as i64;
        if adjusted < self.emin || adjusted >= self.emax || exp >= self.etop() {
            return None;
        }
        let t = &CUT[places];
        let (mut q, rem) = split(m, t);
        self.flags |= Status::ROUNDED;
        if !is_zero(&rem) {
            self.flags |= Status::INEXACT;
            let (gap, below) = limbs::sub(limbs::double(rem, false).0, t.divisor, false);
            let up = limbs::increments(neg, &q, below, is_zero(&gap), self.rounding);
            q = limbs::add(q, [0; 2], up).0;
            if q == TEN[self.p].0 {
                q = TEN[self.p - 1].0;
                exp += 1;
            }
        }
        Some(Decimal::raw(neg, Small(limbs::pair(q)), exp))
    }

    /// Divide nonzero numbers with the scaling of the general path.
    pub(crate) fn quotient_limbs(&mut self, x: &Decimal, y: &Decimal) -> Option<Decimal> {
        if !self.short() {
            return None;
        }
        let (a, b) = (x.coeff.quad()?, y.coeff.quad()?);
        let len = |m| digits((m, [0; 4]), TEN);
        // The scaled dividend has p + 1 more digits than the divisor, at
        // most 141. The quotient has p + 1 or p + 2.
        let (more, fewer) = (self.p + 1 + len(b), len(a));
        let shift = more as i64 - fewer as i64;
        let places = shift.unsigned_abs() as usize;
        let (dividend, divisor) = if shift >= 0 {
            (mul_wide(a, &TEN[places]), b)
        } else {
            // The divisor grows to at most 69 digits.
            ((a, [0; 4]), mul_wide(b, &TEN[places]).0)
        };
        let limbs::Quotient {
            mut quotient, rem, ..
        } = limbs::divide(dividend, divisor);
        let sticky = !is_zero(&rem);
        let mut exp = x.exp - y.exp - shift;
        if !sticky && shift > 0 {
            // Only the zeros introduced by the scaling can go.
            exp += strip(&mut quotient, places) as i64;
        }
        self.seal(x.neg ^ y.neg, (quotient, [0; 4]), exp, sticky)
    }
}
