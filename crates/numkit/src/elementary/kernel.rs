//! Binary floating kernels on a fixed number of 64-bit words.
//!
//! A `Real` carries an upper bound for its own error. The caller accepts
//! a result only if the whole interval rounds to a single decimal value,
//! and otherwise repeats the calculation in the 1024-bit workspace. The
//! word count therefore changes the running time but not the answer.
//!
//! The functions reduce the argument with small tables and sum a short
//! Taylor series. See Johansson, "Efficient implementation of elementary
//! functions in the medium-precision range" (2015), arXiv:1410.7176.
//! Terms far from the leading one use fewer words.
#![expect(
    clippy::indexing_slicing,
    reason = "word indices are below N <= WORDS, and each table index is bounded by its reduction"
)]

use super::tables::{
    ATAN_HI, ATAN_LO, COS_HI, COS_LO, EXP_HI, EXP_LO, LN2, LN10_4, LOG_1, LOG_2, LOG_3, PI_4,
    SIN_HI, SIN_LO,
};

/// The question mark operator is not available in constant functions.
macro_rules! some {
    ($e:expr) => {
        match $e {
            Some(x) => x,
            None => return None,
        }
    };
}
pub(crate) use some;

/// Words in each table entry, and the widest supported kernel.
pub(super) const WORDS: usize = 5;

/// Fraction in [0, 1) in units of 2^-(64 N), least significant word first.
type Frac<const N: usize> = [u64; N];

/// Read the most significant words of a table entry. Error < 1 unit.
#[inline(always)]
const fn top<const N: usize>(x: &[u64; WORDS]) -> Frac<N> {
    let mut z = [0; N];
    let mut i = 0;
    while i < N {
        z[i] = x[WORDS - N + i];
        i += 1;
    }
    z
}

/// Extend or truncate a fraction, keeping its most significant words.
#[inline(always)]
const fn resize<const N: usize, const M: usize>(x: Frac<N>) -> Frac<M> {
    let mut z = [0; M];
    let mut i = 0;
    while i < M {
        if i + N >= M {
            z[i] = x[i + N - M];
        }
        i += 1;
    }
    z
}

/// Widen or narrow an integer, keeping its least significant words.
#[inline(always)]
pub(super) const fn words<const N: usize, const M: usize>(x: [u64; N]) -> [u64; M] {
    let mut z = [0; M];
    let mut i = 0;
    while i < N && i < M {
        z[i] = x[i];
        i += 1;
    }
    z
}

/// Whether every word is zero.
#[inline(always)]
const fn is_zero<const N: usize>(x: Frac<N>) -> bool {
    let mut i = 0;
    let mut any = 0;
    while i < N {
        any |= x[i];
        i += 1;
    }
    any == 0
}

/// One half.
#[inline(always)]
const fn half<const N: usize>() -> Frac<N> {
    let mut z = [0; N];
    z[N - 1] = 1 << 63;
    z
}

/// Two-word fractions as a native integer.
#[inline(always)]
const fn word<const N: usize>(x: Frac<N>) -> u128 {
    (x[1] as u128) << 64 | x[0] as u128
}

/// Split a native integer into two words. Other words stay zero.
#[inline(always)]
const fn split<const N: usize>(n: u128) -> Frac<N> {
    let mut z = [0; N];
    z[0] = n as u64;
    z[1] = (n >> 64) as u64;
    z
}

/// Product rounded down. Columns below the last discarded word are not
/// formed, so the result is at most N units too small.
#[inline(always)]
const fn mul<const N: usize>(a: Frac<N>, b: Frac<N>) -> Frac<N> {
    if N == 1 {
        let mut z = [0; N];
        z[0] = ((a[0] as u128 * b[0] as u128) >> 64) as u64;
        return z;
    }
    if N == 2 {
        let hi = a[1] as u128 * b[1] as u128;
        let x = (a[1] as u128 * b[0] as u128) >> 64;
        let y = (a[0] as u128 * b[1] as u128) >> 64;
        return split(hi + x + y);
    }
    // z holds the discarded column first, then the N result words.
    let mut low = 0u64;
    let mut z = [0u64; N];
    let mut i = 0;
    while i < N {
        let mut carry = 0u128;
        let mut j = N - 1 - i;
        while j < N {
            let k = i + j + 1 - N;
            let slot = if k == 0 { low } else { z[k - 1] };
            let t = a[i] as u128 * b[j] as u128 + slot as u128 + carry;
            if k == 0 {
                low = t as u64;
            } else {
                z[k - 1] = t as u64;
            }
            carry = t >> 64;
            j += 1;
        }
        z[i] = carry as u64;
        i += 1;
    }
    z
}

/// Exact product with one word, returning the integer part separately.
#[inline(always)]
const fn mul_word<const N: usize>(a: Frac<N>, b: u64) -> (u64, Frac<N>) {
    let mut z = a;
    let mut carry = 0u128;
    let mut i = 0;
    while i < N {
        let t = z[i] as u128 * b as u128 + carry;
        z[i] = t as u64;
        carry = t >> 64;
        i += 1;
    }
    (carry as u64, z)
}

/// Sum modulo one and the carry out.
#[inline(always)]
pub(super) const fn add<const N: usize>(a: Frac<N>, b: Frac<N>) -> (Frac<N>, bool) {
    if N == 2 {
        let (z, c) = word(a).overflowing_add(word(b));
        return (split(z), c);
    }
    let mut z = a;
    let mut carry = false;
    let mut i = 0;
    while i < N {
        let (s, c) = a[i].overflowing_add(b[i]);
        let (s, d) = s.overflowing_add(carry as u64);
        z[i] = s;
        carry = c | d;
        i += 1;
    }
    (z, carry)
}

/// Difference modulo one and the borrow out.
#[inline(always)]
pub(super) const fn sub<const N: usize>(a: Frac<N>, b: Frac<N>) -> (Frac<N>, bool) {
    if N == 2 {
        let (z, c) = word(a).overflowing_sub(word(b));
        return (split(z), c);
    }
    let mut z = a;
    let mut borrow = false;
    let mut i = 0;
    while i < N {
        let (s, c) = a[i].overflowing_sub(b[i]);
        let (s, d) = s.overflowing_sub(borrow as u64);
        z[i] = s;
        borrow = c | d;
        i += 1;
    }
    (z, borrow)
}

/// Sum known to stay below one.
#[inline(always)]
const fn plus<const N: usize>(a: Frac<N>, b: Frac<N>) -> Frac<N> {
    add(a, b).0
}

/// Difference known to be nonnegative.
#[inline(always)]
const fn minus<const N: usize>(a: Frac<N>, b: Frac<N>) -> Frac<N> {
    sub(a, b).0
}

/// Multiply by 2^n, dropping any integer part.
#[inline(always)]
pub(super) const fn shl<const N: usize>(a: Frac<N>, n: usize) -> Frac<N> {
    if N == 2 {
        return split(if n < 128 { word(a) << n } else { 0 });
    }
    let (w, b) = (n / 64, n % 64);
    let mut z = [0; N];
    let mut i = 0;
    while i < N {
        let hi = if i >= w { a[i - w] } else { 0 };
        let lo = if i > w { a[i - w - 1] } else { 0 };
        z[i] = if b == 0 { hi } else { hi << b | lo >> (64 - b) };
        i += 1;
    }
    z
}

/// Divide by 2^n, rounding down.
#[inline(always)]
pub(super) const fn shr<const N: usize>(a: Frac<N>, n: usize) -> Frac<N> {
    if N == 2 {
        return split(if n < 128 { word(a) >> n } else { 0 });
    }
    let (w, b) = (n / 64, n % 64);
    let mut z = [0; N];
    let mut i = 0;
    while i < N {
        let lo = if i + w < N { a[i + w] } else { 0 };
        let hi = if i + w + 1 < N { a[i + w + 1] } else { 0 };
        z[i] = if b == 0 { lo } else { lo >> b | hi << (64 - b) };
        i += 1;
    }
    z
}

/// Count leading zero bits.
#[inline(always)]
const fn leading<const N: usize>(a: Frac<N>) -> usize {
    let mut n = 0;
    let mut i = N;
    while i > 0 {
        i -= 1;
        n += a[i].leading_zeros() as usize;
        if a[i] != 0 {
            break;
        }
    }
    n
}

/// Most significant word.
#[inline(always)]
const fn high<const N: usize>(a: Frac<N>) -> u64 {
    a[N - 1]
}

/// Keep only the bits below 2^-n, for n < 64.
#[inline(always)]
const fn below<const N: usize>(mut a: Frac<N>, n: u32) -> Frac<N> {
    a[N - 1] &= u64::MAX >> n;
    a
}

/// Reciprocals of the integers, truncated. The first two slots are unused.
const INVERSE: [[u64; WORDS]; 40] = {
    let mut table = [[0; WORDS]; 40];
    let mut n = 2;
    while n < table.len() {
        table[n] = divide([0; WORDS], 1, n as u128);
        n += 1;
    }
    table
};

/// Reciprocal factorials. Truncations accumulate to less than 2 units.
const FACTORIAL: [[u64; WORDS]; 28] = {
    let mut table = [[0; WORDS]; 28];
    table[2] = INVERSE[2];
    let mut n = 3;
    while n < table.len() {
        table[n] = divide(table[n - 1], 0, n as u128);
        n += 1;
    }
    table
};

/// Long division of (carry + a) by a small integer greater than carry.
const fn divide<const N: usize>(mut a: Frac<N>, mut carry: u128, d: u128) -> Frac<N> {
    let mut i = N;
    while i > 0 {
        i -= 1;
        let t = carry << 64 | a[i] as u128;
        a[i] = (t / d) as u64;
        carry = t % d;
    }
    a
}

/// Coefficients c(k) of a power series, all at most 1/2.
trait Series {
    /// Table holding the coefficients.
    const TABLE: &'static [[u64; WORDS]];
    /// Index of the first coefficient.
    const FIRST: usize;
    /// Distance between consecutive indices.
    const STEP: usize;
}

/// Coefficient of the k-th power.
#[inline(always)]
const fn coefficient<S: Series, const N: usize>(k: usize) -> Frac<N> {
    top(&S::TABLE[S::FIRST + S::STEP * k])
}

/// Declare a coefficient family.
macro_rules! family {
    ($($(#[$doc:meta])* $name:ident($table:ident, $first:literal, $step:literal);)*) => {
        $(
            $(#[$doc])*
            enum $name {}
            impl Series for $name {
                const TABLE: &'static [[u64; WORDS]] = &$table;
                const FIRST: usize = $first;
                const STEP: usize = $step;
            }
        )*
    };
}
family! {
    /// 1/2!, 1/3!, 1/4!, ...
    ExpSeries(FACTORIAL, 2, 1);
    /// 1/3!, 1/5!, 1/7!, ...
    SinSeries(FACTORIAL, 3, 2);
    /// 1/2!, 1/4!, 1/6!, ...
    CosSeries(FACTORIAL, 2, 2);
    /// 1/2, 1/3, 1/4, ...
    LogSeries(INVERSE, 2, 1);
    /// 1/3, 1/5, 1/7, ...
    AtanSeries(INVERSE, 3, 2);
}

/// First index k with c(k) 2^-(bits k + spare) below 2^-goal. The bit
/// length of the leading coefficient word gives an upper bound for c(k).
const fn terms<S: Series>(bits: usize, spare: usize, goal: usize) -> usize {
    let mut k = 0;
    loop {
        let c = S::TABLE[S::FIRST + S::STEP * k][WORDS - 1];
        if bits * k + spare + c.leading_zeros() as usize >= goal {
            return k;
        }
        k += 1;
    }
}

/// Smaller of two indices.
const fn at_most(a: usize, b: usize) -> usize {
    if a < b { a } else { b }
}

/// Extend v = c(k) ± s v downward from `from` (exclusive) to `to`.
#[inline(always)]
const fn stage<S: Series, const N: usize, const ALT: bool>(
    s: Frac<N>,
    mut v: Frac<N>,
    from: usize,
    to: usize,
) -> Frac<N> {
    let mut k = from;
    while k > to {
        k -= 1;
        let t = mul(s, v);
        v = if ALT {
            minus(coefficient::<S, N>(k), t)
        } else {
            plus(coefficient::<S, N>(k), t)
        };
    }
    v
}

/// Sum c(0) ± c(1) s + c(2) s² ± ... for 0 <= s < 2^-BITS, BITS >= 10.
/// The caller multiplies the sum by a factor below 2^-SPARE.
///
/// The tail from index k is scaled by 2^-(BITS k + SPARE). It uses the
/// fewest words whose last place, scaled in the same way, is no larger
/// than one unit. A small c(k) helps to end the series but does not
/// reduce the absolute error of a short fraction. A stage of w words errs by less than w + 3
/// units per step and each older error shrinks by 2^-BITS. After the
/// final scaling, the three transitions, the omitted tail and the
/// truncated coefficients cost less than 6 units in total. All sums stay
/// below one, because c(0) <= 1/2.
#[inline(always)]
const fn series<
    S: Series,
    const N: usize,
    const ALT: bool,
    const BITS: usize,
    const SPARE: usize,
>(
    s: Frac<N>,
) -> Frac<N> {
    /// Index from which w words suffice for the tail.
    const fn cut(n: usize, w: usize, bits: usize, spare: usize) -> usize {
        if w >= n {
            return 0;
        }
        (64 * (n - w)).saturating_sub(spare).div_ceil(bits)
    }
    let end = const { terms::<S>(BITS, SPARE, 64 * N) };
    let one = const { at_most(cut(N, 1, BITS, SPARE), terms::<S>(BITS, SPARE, 64 * N)) };
    let v = stage::<S, 1, ALT>(resize(s), [0], end, one);
    if N == 1 {
        return resize(v);
    }
    let two = const { cut(N, 2, BITS, SPARE) };
    let v = stage::<S, 2, ALT>(resize(s), resize(v), one, two);
    if N == 2 {
        return resize(v);
    }
    let three = const { cut(N, 3, BITS, SPARE) };
    let v = stage::<S, 3, ALT>(resize(s), resize(v), two, three);
    if N == 3 {
        return resize(v);
    }
    stage::<S, N, ALT>(s, resize(v), three, 0)
}

/// Positive number m 2^(e - 64 N) with a normalized significand, whose
/// error is at most `err` units in the last place of m. Zero has no
/// normalized form and only appears with an error that rejects it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Real<const N: usize> {
    /// Significand in [1/2, 1).
    pub(super) m: Frac<N>,
    /// Binary exponent.
    pub(super) e: i64,
    /// Error bound in units of 2^(e - 64 N).
    pub(super) err: u64,
}

/// Larger bounds never decide a rounding. Saturating here keeps the sums
/// and products of bounds in u64. A saturated bound no longer measures
/// anything, so it must survive every later scaling.
const HOPELESS: u64 = 1 << 58;

/// Scale an error bound by a power of two.
const fn magnify(err: u64, n: usize) -> u64 {
    if err == 0 {
        0
    } else if n >= 58 || err >= HOPELESS >> n {
        HOPELESS
    } else {
        err << n
    }
}

/// Scale an error bound by 2^-n, rounding down.
const fn shrink(err: u64, n: usize) -> u64 {
    if err >= HOPELESS {
        HOPELESS
    } else if n >= 64 {
        0
    } else {
        err >> n
    }
}

/// All powers from 10^-80 to 10^80 with 320-bit significands. Positive
/// powers are exact, as 5^80 < 2^186. Negative powers carry a sixth word
/// while dividing, so each entry is truncated by less than one unit.
static POWERS: [([u64; WORDS], i16); 161] = {
    let mut table = [([0; WORDS], 0); 161];
    let mut m = [0, 0, 0, 0, 0, 1 << 63];
    let mut e = 1;
    let mut i = 80;
    loop {
        table[i] = ([m[1], m[2], m[3], m[4], m[5]], e);
        if i == 160 {
            break;
        }
        // 10 m 2^e = (10 m / 16) 2^(e + 4), then normalize.
        let mut j = 0;
        let mut carry = 0;
        while j < 6 {
            let t = m[j] as u128 * 10 + carry;
            m[j] = t as u64;
            carry = t >> 64;
            j += 1;
        }
        let lz = carry.leading_zeros() - 124;
        let bits = 4 - lz;
        j = 0;
        while j < 6 {
            let next = if j == 5 { carry as u64 } else { m[j + 1] };
            m[j] = m[j] >> bits | next << (64 - bits);
            j += 1;
        }
        e += bits as i16;
        i += 1;
    }
    m = [0, 0, 0, 0, 0, 1 << 63];
    e = 1;
    i = 80;
    while i > 0 {
        i -= 1;
        // m / 10 lies in [1/20, 1/10), three or four bits below one half.
        // Shift left first and keep the integer part of the dividend.
        let shift = if m[5] >= 5 << 61 { 3 } else { 4 };
        let carry = m[5] >> (64 - shift);
        let mut j = 5;
        while j > 0 {
            m[j] = m[j] << shift | m[j - 1] >> (64 - shift);
            j -= 1;
        }
        m[0] <<= shift;
        m = divide(m, carry as u128, 10);
        e -= shift as i16;
        table[i] = ([m[1], m[2], m[3], m[4], m[5]], e);
    }
    table
};

impl<const N: usize> Real<N> {
    /// Exact one.
    pub(super) const ONE: Self = {
        let mut m = [0; N];
        m[N - 1] = 1 << 63;
        Self { m, e: 1, err: 0 }
    };

    /// Normalize a fraction with an absolute error.
    #[inline(always)]
    const fn new(m: Frac<N>, e: i64, err: u64) -> Self {
        let n = leading(m);
        Self {
            m: shl(m, n),
            e: e - n as i64,
            err: magnify(err, n),
        }
    }

    /// Convert a nonzero integer without rounding, if it fits.
    #[inline(always)]
    pub(super) const fn integer(c: [u64; 4]) -> Option<Self> {
        let mut m = [0; N];
        let mut i = 0;
        while i < c.len() {
            if i < N {
                m[i] = c[i];
            } else if c[i] != 0 {
                return None;
            }
            i += 1;
        }
        Some(Self::new(m, 64 * N as i64, 0))
    }

    /// Table constant times a power of two.
    #[inline(always)]
    pub(super) const fn table(x: &[u64; WORDS], e: i64) -> Self {
        Self::new(top(x), e, 1)
    }

    /// Power of ten for |n| <= 160.
    #[inline(always)]
    pub(super) const fn ten(n: i64) -> Option<Self> {
        match n {
            -80..=80 => Some(Self::entry(n)),
            81..=160 => Some(Self::entry(80).times(Self::entry(n - 80))),
            -160..=-81 => Some(Self::entry(-80).times(Self::entry(n + 80))),
            _ => None,
        }
    }

    /// Stored power of ten for |n| <= 80.
    #[inline(always)]
    const fn entry(n: i64) -> Self {
        let (m, e) = &POWERS[(n + 80) as usize];
        Self {
            m: top(m),
            e: *e as i64,
            // 5^27 < 2^64, so small powers are exact in every width.
            err: (n < 0 || n > 27) as u64,
        }
    }

    /// Multiply by an integer power of two.
    #[inline(always)]
    pub(super) const fn scale(self, n: i64) -> Self {
        Self {
            e: self.e + n,
            ..self
        }
    }

    /// Normalized product. The truncation costs less than N + 1 units and
    /// a product of two errors less than another one.
    #[inline(always)]
    pub(super) const fn times(self, b: Self) -> Self {
        let m = mul(self.m, b.m);
        let err = self.err + b.err + N as u64 + 2;
        if high(m) >> 63 != 0 {
            return Self {
                m,
                e: self.e + b.e,
                err,
            };
        }
        Self {
            m: shl(m, 1),
            e: self.e + b.e - 1,
            err: magnify(err, 1),
        }
    }

    /// Reciprocal. The first word of 1/(2 m) has a relative error below
    /// 2^-61 and each Newton step doubles the number of correct bits,
    /// leaving 2^-122 (64 units) for N = 2 and rounding errors otherwise.
    #[inline(never)]
    pub(super) const fn recip(self) -> Self {
        let mut r = [0; N];
        r[N - 1] = ((1u128 << 127) / (high(self.m) as u128 + 1)) as u64;
        let mut bits = 60;
        while bits < 64 * N - 8 {
            // m r = 1/2 - d for a small d. Then r + 2 r d is quadratic.
            let p = mul(self.m, r);
            let (d, over) = sub(half(), p);
            if over {
                let d = minus([0; N], d);
                r = minus(r, shl(mul(r, d), 1));
            } else {
                let (z, carry) = add(r, shl(mul(r, d), 1));
                // The limit for m = 1/2 is one, just outside the range.
                r = if carry { [u64::MAX; N] } else { z };
            }
            bits *= 2;
        }
        // 1/(m 2^e) = r 2^(1 - e). An input error scales by 1/m < 2.
        Self::new(r, 1 - self.e, 2 * self.err + 80 + 4 * N as u64)
    }

    /// Quotient of two positive numbers.
    #[inline(always)]
    pub(super) const fn over(self, b: Self) -> Self {
        self.times(b.recip())
    }

    /// Square root. Start from a 64-bit integer root and correct it with
    /// a fixed 60-bit reciprocal. Each step gains at least 59 bits.
    #[inline(never)]
    pub(super) const fn sqrt(self) -> Self {
        let odd = self.e & 1;
        let a = shr(self.m, odd as usize);
        let e = self.e + odd;
        let hi = (a[N - 1] as u128) << 64 | (if N > 1 { a[N - 2] } else { 0 }) as u128;
        let root = hi.isqrt() as u64;
        let mut s = [0; N];
        s[N - 1] = root;
        // 1/(2 s) lies in (1/2, 1].
        let mut y = [0; N];
        let inverse = (1u128 << 127) / root as u128;
        y[N - 1] = if inverse > u64::MAX as u128 {
            u64::MAX
        } else {
            inverse as u64
        };
        let mut bits = 63;
        while bits < 64 * N {
            let (d, over) = sub(a, mul(s, s));
            if over {
                s = minus(s, mul(minus([0; N], d), y));
            } else {
                let (z, carry) = add(s, mul(d, y));
                // The root of a number just below one can round up to it.
                s = if carry { [u64::MAX; N] } else { z };
            }
            bits += 59;
        }
        // The slope of the root is at most one on [1/4, 1).
        Self::new(s, e / 2, self.err + 4 * N as u64 + 8)
    }

    /// Magnitude of the sum or difference, and whether it is negative.
    #[inline(always)]
    pub(super) const fn combine(self, b: Self, subtract: bool) -> (Self, bool) {
        let swap = self.e < b.e || (self.e == b.e && sub(self.m, b.m).1);
        let (x, y) = if swap { (b, self) } else { (self, b) };
        // Any shift beyond the width leaves zero.
        let gap = x.e - y.e;
        let n = if gap > 1 << 20 { 1 << 20 } else { gap as usize };
        let small = shr(y.m, n);
        let err = x.err + shrink(y.err, n) + 2;
        if subtract {
            return (Self::new(minus(x.m, small), x.e, err), swap);
        }
        let (mut m, carry) = add(x.m, small);
        if !carry {
            return (Self { m, e: x.e, err }, false);
        }
        m = shr(m, 1);
        m[N - 1] |= 1 << 63;
        (
            Self {
                m,
                e: x.e + 1,
                err: shrink(err, 1) + 2,
            },
            false,
        )
    }

    /// Sum of two positive numbers.
    #[inline(always)]
    pub(super) const fn plus(self, b: Self) -> Self {
        self.combine(b, false).0
    }

    /// Difference where the exact value is known to be positive. Total
    /// cancellation leaves a zero significand with a useless bound.
    #[inline(always)]
    pub(super) const fn minus(self, b: Self) -> Self {
        let (z, neg) = self.combine(b, true);
        if neg {
            return Self { err: HOPELESS, ..z };
        }
        z
    }

    /// Multiply by 1 + g or 1 - g for a fraction g <= 1/2 with error `err`.
    #[inline(always)]
    const fn adjust(self, g: Frac<N>, err: u64, grow: bool) -> Self {
        let d = mul(self.m, g);
        let err = self.err * 2 + err + N as u64 + 1;
        if !grow {
            return Self::new(minus(self.m, d), self.e, err);
        }
        let (mut m, carry) = add(self.m, d);
        if !carry {
            return Self { m, e: self.e, err };
        }
        m = shr(m, 1);
        m[N - 1] |= 1 << 63;
        Self {
            m,
            e: self.e + 1,
            err: shrink(err, 1) + 2,
        }
    }

    /// Value as a fraction, for numbers below one, with its error.
    #[inline(always)]
    const fn fraction(self) -> (Frac<N>, u64) {
        let n = if self.e >= 0 {
            0
        } else if self.e < -(1 << 20) {
            1 << 20
        } else {
            -self.e as usize
        };
        (shr(self.m, n), shrink(self.err, n) + 2)
    }

    /// Split into an integer below 2^40 and a fraction with its error.
    #[inline(always)]
    const fn floor(self) -> Option<(u64, Frac<N>, u64)> {
        if self.e <= 0 {
            let (f, err) = self.fraction();
            return Some((0, f, err));
        }
        if self.e > 40 {
            return None;
        }
        let n = self.e as usize;
        Some((
            high(self.m) >> (64 - n),
            shl(self.m, n),
            magnify(self.err, n),
        ))
    }

    /// Ten to the power ±t as a significand in [1, 10] and a decade.
    ///
    /// With r = ln(10) frac(t) = i/32 + j/1024 + s and s < 2^-10, the
    /// result is exp(i/32) exp(j/1024) (1 + s + s² (1/2! + s/3! + ...)).
    /// An error of d units in the fraction becomes at most 2.31 d in r.
    #[inline(never)]
    pub(super) const fn exp10(self, neg: bool) -> Option<(Self, i64)> {
        let (q, mut f, err) = some!(self.floor());
        let mut k = q as i64;
        if neg {
            k = -k;
            if !is_zero(f) {
                f = minus([0; N], f);
                k -= 1;
            }
        }
        let y = mul(f, top(&LN10_4));
        let i = (high(y) >> 57) as usize;
        let j = (high(y) >> 52 & 31) as usize;
        let s = shl(below(y, 12), 2);
        let err = 4 * (err + N as u64 + 2);
        let v = series::<ExpSeries, N, false, 10, 20>(s);
        let grow = plus(s, mul(s, mul(s, v)));
        if i >= EXP_HI.len() {
            return None;
        }
        let p = mul(top(&EXP_HI[i]), top(&EXP_LO[j]));
        let m = plus(p, mul(p, grow));
        Some((Self::new(m, 5, err + 4 * N as u64 + 14), k))
    }

    /// exp(±x) - 1 as a magnitude, for x < 2^-10.
    #[inline(never)]
    pub(super) const fn exp_m1_small(self, neg: bool) -> Self {
        let (s, err) = self.fraction();
        if neg {
            let v = series::<ExpSeries, N, true, 10, 10>(s);
            return self.adjust(mul(s, v), err + 2 * N as u64 + 6, false);
        }
        let v = series::<ExpSeries, N, false, 10, 10>(s);
        self.adjust(mul(s, v), err + 2 * N as u64 + 6, true)
    }

    /// |ln(1 ± x)| for x < 2^-20.
    #[inline(never)]
    pub(super) const fn ln_1p_small(self, neg: bool) -> Self {
        let (s, err) = self.fraction();
        if neg {
            let v = series::<LogSeries, N, false, 20, 20>(s);
            return self.adjust(mul(s, v), err + 2 * N as u64 + 6, true);
        }
        let v = series::<LogSeries, N, true, 20, 20>(s);
        self.adjust(mul(s, v), err + 2 * N as u64 + 6, false)
    }

    /// atan(x) or atanh(x) for x < 2^-10.
    #[inline(never)]
    pub(super) const fn atan_small<const HYPERBOLIC: bool>(self) -> Self {
        let (x, err) = self.fraction();
        let z = mul(x, x);
        // z errs by less than 2^-9 err + N + 1 units.
        let err = err + 3 * N as u64 + 8;
        if HYPERBOLIC {
            let v = series::<AtanSeries, N, false, 20, 20>(z);
            return self.adjust(mul(z, v), err, true);
        }
        let v = series::<AtanSeries, N, true, 20, 20>(z);
        self.adjust(mul(z, v), err, false)
    }

    /// sin(x) or sinh(x) for x < 2^-10.
    #[inline(never)]
    pub(super) const fn sin_small<const HYPERBOLIC: bool>(self) -> Self {
        let (x, err) = self.fraction();
        let z = mul(x, x);
        let err = err + 3 * N as u64 + 8;
        if HYPERBOLIC {
            let v = series::<SinSeries, N, false, 20, 20>(z);
            return self.adjust(mul(z, v), err, true);
        }
        let v = series::<SinSeries, N, true, 20, 20>(z);
        self.adjust(mul(z, v), err, false)
    }

    /// cosh(x) for x < 2^-10.
    pub(super) const fn cosh_small(self) -> Self {
        let (x, err) = self.fraction();
        let z = mul(x, x);
        let v = series::<CosSeries, N, false, 20, 20>(z);
        Self::ONE.adjust(mul(z, v), err + 3 * N as u64 + 8, true)
    }

    /// cos(x) for x < 2^-10.
    #[inline(never)]
    pub(super) const fn cos_small(self) -> Self {
        let (x, err) = self.fraction();
        let z = mul(x, x);
        let v = series::<CosSeries, N, true, 20, 20>(z);
        Self::ONE.adjust(mul(z, v), err + 3 * N as u64 + 8, false)
    }

    /// Nearest integer modulo 256, whether it lies above, and the distance.
    #[inline(always)]
    pub(super) const fn nearest(self) -> Option<(u8, bool, Self)> {
        let (q, f, err) = some!(self.floor());
        let above = high(f) >> 63 != 0;
        let f = if above { minus([0; N], f) } else { f };
        Some((
            (q as u8).wrapping_add(above as u8),
            above,
            Self::new(f, 0, err),
        ))
    }

    /// Signed logarithm of x 10^d, as a sign and a magnitude.
    ///
    /// Write x = f 2^e. Three multipliers near 1/f, 1 and 1 with 9, 11 and
    /// 12 bits reduce f to 1 + t for 0 <= t < 2^-15.9. Their logarithms
    /// come from tables. Each table and each reduction costs one unit.
    /// The integer multiples of ln(2) and ln(10)/4 cost |e| + 4 |d|.
    #[inline(never)]
    pub(super) const fn ln(self, d: i64) -> (bool, Self) {
        /// Multipliers C / 2^8 = ceil(2^15 / i) / 2^8 for i = 64..127.
        static FIRST: [u16; 64] = {
            let mut table = [0; 64];
            let mut i = 0;
            while i < 64 {
                table[i] = (1u32 << 15).div_ceil(i as u32 + 64) as u16;
                i += 1;
            }
            table
        };
        /// Numerators of 1 - U / 2^16 with U = floor(2^16 i / (2^11 + i)).
        static SECOND: [u32; 48] = {
            let mut table = [0; 48];
            let mut i = 0;
            while i < 48 {
                table[i] = ((i << 16) / (2048 + i)) as u32;
                i += 1;
            }
            table
        };
        /// Numerators of 1 - U / 2^21 with U = floor(2^21 i / (2^16 + i)).
        static THIRD: [u32; 68] = {
            let mut table = [0; 68];
            let mut i = 0;
            while i < 68 {
                table[i] = ((i << 21) / (65536 + i)) as u32;
                i += 1;
            }
            table
        };

        /// Add or subtract a product with a table constant.
        #[inline(always)]
        const fn accumulate<const N: usize>(
            (int, acc): (i64, Frac<N>),
            neg: bool,
            (n, f): (u64, Frac<N>),
        ) -> (i64, Frac<N>) {
            let (z, carry) = if neg { sub(acc, f) } else { add(acc, f) };
            let n = n as i64 + carry as i64;
            (if neg { int - n } else { int + n }, z)
        }

        /// (1 + t)(1 - u / 2^bits) - 1, which each multiplier keeps >= 0.
        #[inline(always)]
        const fn reduce<const N: usize>(t: Frac<N>, u: u32, bits: u32) -> Frac<N> {
            let (carry, low) = mul_word(t, (u as u64) << (64 - bits));
            let _ = low;
            // The product is carry + low units of 2^-64, a shift by one
            // whole word. Rebuild it from the integer part and the top words.
            let mut p = [0; N];
            let mut i = 0;
            while i + 1 < N {
                p[i] = low[i + 1];
                i += 1;
            }
            p[N - 1] = carry;
            let mut z = minus(t, p);
            z[N - 1] = z[N - 1].wrapping_sub((u as u64) << (64 - bits));
            z
        }

        let i = (high(self.m) >> 57) as usize - 64;
        let (int, low) = mul_word(self.m, FIRST[i & 63] as u64);
        let mut t = shr(low, 8);
        t[N - 1] |= (int - 256) << 56;
        let j = (high(t) >> 53) as usize;
        let t = reduce(t, SECOND[at_most(j, 47)], 16);
        let k = (high(t) >> 48) as usize;
        let t = reduce(t, THIRD[at_most(k, 67)], 21);
        let v = series::<LogSeries, N, true, 15, 30>(t);
        let sum = minus(t, mul(t, mul(t, v)));
        let sum = plus(
            sum,
            plus(top(&LOG_2[at_most(j, 47)]), top(&LOG_3[at_most(k, 67)])),
        );

        // Two's complement accumulator with a signed integer part.
        let acc = (0, sum);
        let acc = accumulate(acc, true, (0, top(&LOG_1[i & 63])));
        let acc = accumulate(acc, self.e < 0, mul_word(top(&LN2), self.e.unsigned_abs()));
        let (mut int, mut acc) = if d == 0 {
            acc
        } else {
            accumulate(acc, d < 0, mul_word(top(&LN10_4), 4 * d.unsigned_abs()))
        };
        let neg = int < 0;
        if neg {
            let (z, borrow) = sub([0; N], acc);
            acc = z;
            int = -int - borrow as i64;
        }
        // An error in f is at most doubled by 1/f.
        let err = 2 * self.err + self.e.unsigned_abs() + 4 * d.unsigned_abs() + 3 * N as u64 + 24;
        if int == 0 {
            return (neg, Self::new(acc, 0, err));
        }
        let n = 64 - int.leading_zeros() as usize;
        let mut m = shr(acc, n);
        m[N - 1] |= (int as u64) << (64 - n);
        let z = Self {
            m,
            e: n as i64,
            err: shrink(err, n) + 2,
        };
        (neg, z)
    }

    /// Angle of the point (x, self) in the first quadrant.
    ///
    /// Rotate by atan(q/32) and atan(q/1024) with q read from the leading
    /// words, then divide once. The remaining tangent is below 2^-10.
    #[inline(never)]
    pub(super) const fn atan2(self, x: Self) -> Self {
        /// (y - x q / 2^bits, x + y q / 2^bits), each off by one unit more.
        #[inline(always)]
        const fn rotate<const N: usize>(
            y: Frac<N>,
            x: Frac<N>,
            q: u64,
            bits: usize,
        ) -> (Frac<N>, Frac<N>) {
            (sub(y, part(x, q, bits)).0, plus(x, part(y, q, bits)))
        }

        /// a q / 2^bits, rounded down.
        #[inline(always)]
        const fn part<const N: usize>(a: Frac<N>, q: u64, bits: usize) -> Frac<N> {
            let (carry, low) = mul_word(a, q);
            let mut z = shr(low, bits);
            z[N - 1] |= carry << (64 - bits);
            z
        }

        /// Leading words of y / x in units of 2^-bits, at most 32.
        #[inline(always)]
        const fn ratio<const N: usize>(y: Frac<N>, x: Frac<N>, bits: u32) -> u64 {
            let q = high(y) / ((high(x) >> bits) + 1);
            if q > 32 { 32 } else { q }
        }

        let swap = self.e > x.e || (self.e == x.e && sub(x.m, self.m).1);
        let (a, b) = if swap { (x, self) } else { (self, x) };
        let gap = b.e - a.e;
        let (sum, err) = if gap >= 12 {
            let z = a.over(b).atan_small::<false>();
            if !swap {
                return z;
            }
            z.fraction()
        } else {
            // Two spare bits keep both rotated legs below one.
            let x = shr(b.m, 2);
            let y = shr(a.m, 2 + gap as usize);
            let q = ratio(y, x, 5);
            let (y, x) = rotate(y, x, q, 5);
            let r = ratio(y, x, 10);
            let (y, x) = rotate(y, x, r, 10);
            // Both legs err by at most this. The hypotenuse exceeds 1/8.
            // Dividing by x >= 1/8 turns d units into 8 d (1 + t).
            let legs = shrink(a.err, gap as usize) + b.err + 10;
            let (t, err) = if is_zero(y) {
                ([0; N], 9 * legs)
            } else {
                let t = Self::new(y, 0, 0).over(Self::new(x, 0, 0));
                if t.e > -9 {
                    // Rounded leading words can only exceed 2^-10 slightly.
                    return Self { err: HOPELESS, ..t };
                }
                let t = t.atan_small::<false>();
                let (f, err) = t.fraction();
                (f, err + 9 * legs)
            };
            let sum = plus(
                t,
                plus(top(&ATAN_HI[q as usize]), top(&ATAN_LO[r as usize])),
            );
            if !swap {
                return Self::new(sum, 0, err + 4);
            }
            (sum, err + 4)
        };
        // pi/2 - a = 2 (pi/4 - a/2)
        Self::new(minus(top(&PI_4), shr(sum, 1)), 1, shrink(err, 1) + 4)
    }

    /// Sine and cosine for 0 < x < 0.8.
    ///
    /// For x = i/32 + j/1024 + s and s < 2^-10, apply the addition formulas
    /// from the inside out. Tables hold cos/2 so that every value is
    /// a fraction. Each pair of products costs at most 4 N + 8 units.
    #[inline(never)]
    pub(super) const fn sin_cos(self) -> (Self, Self) {
        /// Addition formulas for halved cosines. sin(a+b) = 2 (sa cb + ca sb)
        /// and cos(a+b)/2 = 2 ca cb - sa sb / 2.
        #[inline(always)]
        const fn turn<const N: usize>(
            (sa, ca): (Frac<N>, Frac<N>),
            (sb, cb): (Frac<N>, Frac<N>),
        ) -> (Frac<N>, Frac<N>) {
            (
                shl(plus(mul(sa, cb), mul(ca, sb)), 1),
                minus(shl(mul(ca, cb), 1), shr(mul(sa, sb), 1)),
            )
        }

        let (a, err) = self.fraction();
        let i = (high(a) >> 59) as usize;
        let j = (high(a) >> 54 & 31) as usize;
        let s = below(a, 10);
        let z = mul(s, s);
        let sin = minus(s, mul(s, mul(z, series::<SinSeries, N, true, 20, 30>(z))));
        // 1 - cos(s)
        let versed = mul(z, series::<CosSeries, N, true, 20, 20>(z));
        let cos = minus(half(), shr(versed, 1));
        let (sin, cos) = if j == 0 {
            (sin, cos)
        } else {
            turn((top(&SIN_LO[j]), top(&COS_LO[j])), (sin, cos))
        };
        let (sin, cos) = if i == 0 {
            (sin, cos)
        } else {
            let i = at_most(i, 25);
            turn((top(&SIN_HI[i]), top(&COS_HI[i])), (sin, cos))
        };
        let err = err + 16 * N as u64 + 64;
        (Self::new(sin, 0, err), Self::new(cos, 1, err))
    }
}

impl<const N: usize> Real<N> {
    /// Integer in units of a power of ten filling most of N words, with
    /// its error and exponent.
    #[inline(never)]
    pub(super) const fn scaled(self) -> Option<(Frac<N>, u64, i64)> {
        if self.err >= HOPELESS || self.e < -300 || self.e >= 300 {
            return None;
        }
        let shift = ((64 * N as i64 - 4 - self.e) * 1233) >> 12;
        let z = self.times(some!(Self::ten(shift)));
        if z.e < 0 || z.e >= 64 * N as i64 {
            return None;
        }
        let drop = 64 * N - z.e as usize;
        Some((shr(z.m, drop), (z.err >> at_most(drop, 63)) + 2, -shift))
    }
}

/// Decimal significand below 10^p, in units of 10^exp, plus a fraction.
pub(super) struct Digits<const N: usize> {
    /// Integer part.
    pub(super) int: Frac<N>,
    /// Leading word of the fraction.
    pub(super) frac: u64,
    /// Error in units of the last place of `frac`.
    pub(super) err: u64,
    /// Exponent of the integer part.
    pub(super) exp: i64,
}

impl<const N: usize> Real<N> {
    /// Exact 10^n for 0 <= n <= 80 as an integer of N words.
    #[inline(always)]
    const fn limit(n: i64) -> Frac<N> {
        let (m, e) = &POWERS[(n + 80) as usize];
        shr(top(m), 64 * N - *e as usize)
    }

    /// Integer part of the product with 10^shift, the product, and the
    /// bit length of the integer part, which leaves at least one word.
    #[inline(always)]
    const fn shifted(self, shift: i64) -> Option<(Frac<N>, Self, usize)> {
        let z = self.times(some!(Self::ten(shift)));
        if z.e < 0 || z.e > 64 * N as i64 - 64 {
            return None;
        }
        let n = z.e as usize;
        Some((shr(z.m, 64 * N - n), z, n))
    }

    /// Scale to exactly p integer digits for p <= 76. The fraction must keep
    /// at least one word beyond the error to be useful.
    #[inline(never)]
    pub(super) const fn digits(self, p: i64) -> Option<Digits<N>> {
        if self.err >= HOPELESS || self.e < -300 || self.e >= 300 {
            return None;
        }
        // 2^(e-1) <= x < 2^e. 1233/4096 underestimates log10(2) by less
        // than 2^-15, so the decimal order is this estimate or one more.
        let order = ((self.e - 1) * 1233) >> 12;
        let mut shift = p - 1 - order;
        let (mut int, mut z, mut n) = some!(self.shifted(shift));
        if !sub(int, Self::limit(p)).1 {
            shift -= 1;
            (int, z, n) = some!(self.shifted(shift));
        }
        if sub(int, Self::limit(p - 1)).1 {
            return None;
        }
        // Bring the error to the scale of the leading fraction word.
        let drop = 64 * (N - 1) - n;
        let err = if drop >= 63 { 0 } else { z.err >> drop };
        Some(Digits {
            int,
            frac: high(shl(z.m, n)),
            err: err + 2,
            exp: -shift,
        })
    }
}
