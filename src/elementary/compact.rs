//! Integer sine, cosine and tangent for decimal32 and decimal64.
//! Return a word only if the error interval has one decimal rounding.
//! Ambiguous cases use the original 128-decimal-place evaluation.

use super::{TURNS, Trig};
use crate::{Kind, interchange::Decoded};

/// Binary scale for polynomial evaluation. Products use two 43-bit halves.
const ONE: u128 = 1 << 86;

/// First exponent in the phase table. Smaller inputs are handled separately.
const FIRST: i64 = -24;

/// Fractional turns for 10^e, e = -24..369. Starting 64 decimal places
/// beyond the last entry, prepend one digit at a time. Each truncation
/// loses less than one unit at bit 192, and older errors decay by 1/10.
/// The table uses the same reciprocal of 2π as the wide path.
#[expect(
    clippy::indexing_slicing,
    reason = "all indices checked at compile time"
)]
static PHASE: [[u64; 3]; (370 - FIRST) as usize] = {
    let mut table = [[0; 3]; (370 - FIRST) as usize];
    let mut value = [0u64; 3];
    let mut e = 370 + 64;
    while e > FIRST {
        e -= 1;
        let mut r = if e < 0 {
            0
        } else {
            (TURNS[e as usize] - b'0') as u128
        };
        let mut j = 0;
        while j < 3 {
            let n = (r << 64) | value[j] as u128;
            value[j] = (n / 10) as u64;
            r = n % 10;
            j += 1;
        }
        if e < 370 {
            table[(e - FIRST) as usize] = value;
        }
    }
    table
};

/// Multiply in units of 2^-86, omitting the low-low product.
/// For x,y <= ONE, the omitted part and truncation each cost <1 unit.
#[inline]
const fn mul(x: u128, y: u128) -> u128 {
    const MASK: u128 = (1 << 43) - 1;
    let (a, b) = (x >> 43, x & MASK);
    let (c, d) = (y >> 43, y & MASK);
    a * c + ((a * d + b * c) >> 43)
}

/// Fractional turns modulo one, keeping the high 128 bits of the
/// 192-bit fraction after multiplication. Error <2 units at bit 128
/// since the coefficient is below 10^16. Round to the nearest quadrant.
#[inline]
fn reduce(x: Decoded) -> Option<(u8, bool, u128)> {
    let &[a, b, c] = PHASE.get((x.exp - FIRST) as usize)?;
    let k = x.coeff;
    let phase = ((u128::from(a) << 64) | u128::from(b))
        .wrapping_mul(k)
        .wrapping_add((u128::from(c) * k) >> 64);
    let q = (phase.wrapping_add(1 << 125) >> 126) as u8;
    let r = phase.wrapping_sub(u128::from(q) << 126) as i128;
    // floor(π/4 * 2^86). The residual is at most 1/8 turn.
    const QUARTER_PI: u128 = 60767239578181417292607896;
    let t = r.unsigned_abs() >> (125 - 86);
    Some((q, r < 0, mul(t, QUARTER_PI)))
}

/// Truncated Taylor polynomials on [0, π/4]. The omitted terms
/// (orders 27 and 26) are below 2^-86. In units of 2^-86 the
/// argument error is <5 (phase, truncation, constant and product).
/// The square thus has error <11. Each Horner step adds <14
/// (square error, product and coefficient), and contracts the
/// previous error by <0.62. Including the last multiplication,
/// 64 units bound the error of either component.
#[inline]
const fn component(a: u128, square: u128, sine: bool) -> u128 {
    let mut v = 0;
    macro_rules! step {
        ($n:literal) => {
            v = if sine {
                reciprocal_factorial($n + 1)
            } else {
                reciprocal_factorial($n)
            } - mul(v, square);
        };
    }
    step!(24);
    step!(22);
    step!(20);
    step!(18);
    step!(16);
    step!(14);
    step!(12);
    step!(10);
    step!(8);
    step!(6);
    step!(4);
    step!(2);
    let p = ONE - mul(v, square);
    if sine { mul(a, p) } else { p }
}

/// Coefficient 1/n! at the polynomial scale, n <= 25.
#[inline]
const fn reciprocal_factorial(n: u32) -> u128 {
    let mut p = ONE;
    let mut i = 2;
    while i <= n {
        p /= i as u128;
        i += 1;
    }
    p
}

/// Return the nearest p-digit word for v/w. Normalize before dropping
/// 16 binary places so both products with 10^p fit in 128 bits.
/// At any boundary t in [0,1], the error in v - t*w is bounded by
/// the sum of the two absolute errors. Reject uncertain decades and
/// midpoints, including a possible carry into the next decade.
#[inline]
const fn rounded(neg: bool, mut v: u128, mut w: u128, p: usize) -> Option<Decoded> {
    const ERROR: u128 = 64;
    // Near an axis the scaled uncertainty can swamp the last digit.
    // This bound also limits either normalization factor to 10^18.
    if v < 1 << 30 || w < 1 << 30 {
        return None;
    }
    let mut e = -(p as i64);
    let mut error = 2 * ERROR;
    while v >= w {
        w *= 10;
        e += 1;
        error *= 10;
    }
    while v * 10 < w {
        v *= 10;
        e -= 1;
        error *= 10;
    }
    let d = 10u128.pow(p as u32);
    let tolerance = ((error >> 16) + 3) * d;
    let m = (v >> 16) * d;
    let b = w >> 16;
    if m < b * (d / 10) + tolerance || m + tolerance >= b * d {
        return None;
    }
    let mut q = m / b;
    let r = m % b;
    if r.abs_diff(b / 2) <= tolerance {
        return None;
    }
    if r > b / 2 {
        q += 1;
        if q == d {
            q /= 10;
            e += 1;
        }
    }
    Some(Decoded::finite(neg, q, e))
}

/// Small arguments have a known rounding before range reduction.
/// Keep the existing quantum for the very smallest inputs.
#[inline]
fn small(x: Decoded, p: usize) -> Option<(Decoded, Decoded)> {
    let order = i64::from(x.coeff.ilog10());
    let adj = x.exp + order;
    if adj < -45 {
        return Some((x, Decoded::finite(false, 1, 0)));
    }
    if !(-40..-9).contains(&adj) {
        // The wide workspace can affect the quantum at -45..-41.
        return None;
    }
    // |sin(x)-x| and |tan(x)-x| are below |x|^3, while
    // 1-cos(x) <= x^2/2. All three round to the padded leading term.
    let places = p as i64 - 1;
    let m = x.coeff * 10u128.pow((places - order) as u32);
    Some((
        Decoded::finite(x.neg, m, adj - places),
        Decoded::finite(false, 10u128.pow(places as u32), -places),
    ))
}

/// Return the sine and cosine signs, whether to exchange the two
/// components and the magnitude of the reduced argument.
#[inline]
fn octant(x: Decoded) -> Option<(bool, bool, bool, u128)> {
    let (q, negative, a) = reduce(x)?;
    let swap = q & 1 != 0;
    let sn = x.neg ^ (q >= 2) ^ (!swap && negative);
    let cn = (q == 1 || q == 2) ^ (swap && negative);
    Some((sn, cn, swap, a))
}

/// Shared by the BID and DPD encoders. Only evaluate the requested
/// component unless the quotient needs both.
#[inline]
pub(crate) fn try_trig(op: Trig, x: Decoded, p: usize) -> Option<Decoded> {
    if x.kind != Kind::Finite || x.coeff == 0 {
        return None;
    }
    if x.exp < -9
        && let Some((s, c)) = small(x, p)
    {
        return Some(if op == Trig::Cos { c } else { s });
    }
    let (sn, cn, swap, a) = octant(x)?;
    let square = mul(a, a);
    match op {
        Trig::Sin => rounded(sn, component(a, square, !swap), ONE, p),
        Trig::Cos => rounded(cn, component(a, square, swap), ONE, p),
        Trig::Tan => rounded(
            sn ^ cn,
            component(a, square, !swap),
            component(a, square, swap),
            p,
        ),
    }
}

/// One range reduction and one square for both components.
#[inline]
pub(crate) fn try_sin_cos(x: Decoded, p: usize) -> Option<(Decoded, Decoded)> {
    if x.kind != Kind::Finite || x.coeff == 0 {
        return None;
    }
    if x.exp < -9
        && let Some(pair) = small(x, p)
    {
        return Some(pair);
    }
    let (sn, cn, swap, a) = octant(x)?;
    let square = mul(a, a);
    let s = rounded(sn, component(a, square, !swap), ONE, p)?;
    let c = rounded(cn, component(a, square, swap), ONE, p)?;
    Some((s, c))
}

#[cfg(test)]
mod tests {
    use super::{Trig, try_sin_cos, try_trig};
    use crate::{
        DecimalTrig, Dpd32, Dpd64, d32, d64,
        elementary::{self, Output},
        interchange::Decoded,
    };

    /// Compare encoded words with the wide path, including the small-value
    /// transition and the extreme exponents of both interchange formats.
    #[test]
    fn every_exponent() {
        macro_rules! check {
            ($bid:ty, $dpd:ty, $low:expr, $high:expr) => {{
                let mut accepted = 0;
                for e in $low..=$high {
                    let x = Decoded::finite(e % 2 == 0, u128::from(<$bid>::MAX_COEFFICIENT), e);
                    let a = <$bid>::encode(x);
                    let b = <$dpd>::encode(x);
                    let (s, c) = a.try_sin_cos().unwrap();
                    let (u, v) = b.try_sin_cos().unwrap();
                    assert_eq!(s.to_bits(), u.to_bid_bits());
                    assert_eq!(c.to_bits(), v.to_bid_bits());
                    for (op, value) in [
                        (Trig::Sin, s),
                        (Trig::Cos, c),
                        (Trig::Tan, a.try_tan().unwrap()),
                    ] {
                        let Output::Finite(wide) = elementary::trig(op, x.into()) else {
                            panic!("expected a finite reference result");
                        };
                        let bits = <$bid>::rounded(wide).to_bits();
                        assert_eq!(value.to_bits(), bits, "{op:?}({a})");
                        if let Some(z) = try_trig(op, x, <$bid>::DIGITS) {
                            assert_eq!(<$bid>::encode(z).to_bits(), bits);
                            accepted += 1;
                        }
                    }
                }
                assert!(accepted > 2 * ($high - $low));
            }};
        }
        check!(d32, Dpd32, -101, 90);
        check!(d64, Dpd64, -398, 369);
    }

    /// The last decimal place changes the sign across π/2. These
    /// inputs require the wide path to resolve the small denominator.
    #[test]
    fn quadrant_boundary() {
        for (x, y) in [
            ("1.570796326794896", "1614905391523416"),
            ("1.570796326794897", "-2626266436731868"),
        ] {
            let a = x.parse::<d64>().unwrap();
            assert!(try_sin_cos(a.fields(), 16).is_none());
            assert!(try_trig(Trig::Tan, a.fields(), 16).is_none());
            assert_eq!(a.try_tan().unwrap(), y.parse::<d64>().unwrap());
            assert_eq!((-a).try_tan().unwrap(), -y.parse::<d64>().unwrap());
        }
    }
}
