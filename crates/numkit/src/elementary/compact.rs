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

/// Maximum turn distance for the small-angle approximation in near_axis.
const AXIS_LIMIT: u128 = 1 << 86;

/// Stop the fast path if the rounding interval is ambiguous.
macro_rules! known {
    ($v:expr) => {
        match $v {
            Some(v) => v,
            None => return None,
        }
    };
}

/// Fractional turns modulo one, keeping the high 128 bits of the
/// 192-bit fraction after multiplication. Error <2 units at bit 128
/// since the coefficient is below 10^16. Round to the nearest quadrant.
#[inline]
const fn reduce(x: Decoded) -> Option<(u8, bool, u128)> {
    let i = (x.exp - FIRST) as usize;
    if i >= PHASE.len() {
        return None;
    }
    #[expect(
        clippy::indexing_slicing,
        reason = "checked against the phase table length"
    )]
    let [a, b, c] = PHASE[i];
    let k = x.coeff;
    let phase = (((a as u128) << 64) | (b as u128))
        .wrapping_mul(k)
        .wrapping_add(((c as u128) * k) >> 64);
    let q = (phase.wrapping_add(1 << 125) >> 126) as u8;
    let r = phase.wrapping_sub((q as u128) << 126) as i128;
    Some((q, r < 0, r.unsigned_abs()))
}

/// Convert a distance in units of 2^-128 turns to 2^-86 radians.
#[inline]
const fn radians(phase: u128) -> u128 {
    // floor(π/4 * 2^86). The residual is at most 1/8 turn.
    const QUARTER_PI: u128 = 60767239578181417292607896;
    mul(phase >> (125 - 86), QUARTER_PI)
}

/// At most 2^-42 turns from an axis, |δ| < 1.44e-12 radians.
/// Both sin(δ) and tan(δ) differ from δ by less than |δ|³.
/// Scale the phase by 10^11 *before* discarding any bits. In units of
/// 2^-86 the scaled cubic error is below 24, the phase error below 1
/// and radians() costs less than 4 more. This fits rounded()'s budget
/// of 64, also when the small tangent is the denominator of a cotangent.
#[inline]
const fn near_axis(neg: bool, phase: u128, p: usize, reciprocal: bool) -> Option<Decoded> {
    const SHIFT: i64 = 11;
    let a = radians(phase * 10u128.pow(SHIFT as u32));
    let mut z = if reciprocal {
        known!(rounded(neg, ONE, a, p))
    } else {
        known!(rounded(neg, a, ONE, p))
    };
    // The 2^30 minimum in rounded() keeps the unscaled magnitude
    // above 10^-28 (or its reciprocal below 10^28) in either format.
    z.exp += if reciprocal { SHIFT } else { -SHIFT };
    Some(z)
}

/// 1 - cos(δ) <= δ²/2, below half a decimal64 ulp at one.
#[inline]
const fn unit(neg: bool, p: usize) -> Decoded {
    Decoded::finite(neg, 10u128.pow(p as u32 - 1), 1 - p as i64)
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
const fn small(x: Decoded, p: usize) -> Option<(Decoded, Decoded)> {
    let order = x.coeff.ilog10() as i64;
    let adj = x.exp + order;
    if adj < -45 {
        return Some((x, Decoded::finite(false, 1, 0)));
    }
    if adj < -40 || adj >= -9 {
        // The wide workspace can affect the quantum at -45..-41.
        return None;
    }
    // |sin(x)-x| and |tan(x)-x| are below |x|^3, while
    // 1-cos(x) <= x^2/2. All three round to the padded leading term.
    let places = p as i64 - 1;
    let m = x.coeff * 10u128.pow((places - order) as u32);
    Some((Decoded::finite(x.neg, m, adj - places), unit(false, p)))
}

/// Return the sine and cosine signs, whether to exchange the two
/// components and distance to the nearest axis in units of 2^-128 turns.
#[inline]
const fn octant(x: Decoded) -> Option<(bool, bool, bool, u128)> {
    let (q, negative, phase) = known!(reduce(x));
    let swap = q & 1 != 0;
    let sn = x.neg ^ (q >= 2) ^ (!swap && negative);
    let cn = (q == 1 || q == 2) ^ (swap && negative);
    Some((sn, cn, swap, phase))
}

/// Shared by the BID and DPD encoders. Only evaluate the requested
/// component unless the quotient needs both.
#[inline]
pub(crate) const fn try_trig(op: Trig, x: Decoded, p: usize) -> Option<Decoded> {
    if !matches!(x.kind, Kind::Finite) || x.coeff == 0 {
        return None;
    }
    if x.exp < -9
        && let Some((s, c)) = small(x, p)
    {
        return Some(if matches!(op, Trig::Cos) { c } else { s });
    }
    let (sn, cn, swap, phase) = known!(octant(x));
    if phase <= AXIS_LIMIT {
        return match op {
            Trig::Sin if swap => Some(unit(sn, p)),
            Trig::Cos if !swap => Some(unit(cn, p)),
            Trig::Sin => near_axis(sn, phase, p, false),
            Trig::Cos => near_axis(cn, phase, p, false),
            Trig::Tan => near_axis(sn ^ cn, phase, p, swap),
        };
    }
    let a = radians(phase);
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
pub(crate) const fn try_sin_cos(x: Decoded, p: usize) -> Option<(Decoded, Decoded)> {
    if !matches!(x.kind, Kind::Finite) || x.coeff == 0 {
        return None;
    }
    if x.exp < -9
        && let Some(pair) = small(x, p)
    {
        return Some(pair);
    }
    let (sn, cn, swap, phase) = known!(octant(x));
    if phase <= AXIS_LIMIT {
        return if swap {
            Some((unit(sn, p), known!(near_axis(cn, phase, p, false))))
        } else {
            Some((known!(near_axis(sn, phase, p, false)), unit(cn, p)))
        };
    }
    let a = radians(phase);
    let square = mul(a, a);
    let s = known!(rounded(sn, component(a, square, !swap), ONE, p));
    let c = known!(rounded(cn, component(a, square, swap), ONE, p));
    Some((s, c))
}

#[cfg(test)]
mod tests {
    use super::{AXIS_LIMIT, Trig, near_axis, reduce, try_sin_cos, try_trig};
    use crate::{
        Dpd32, Dpd64, d32, d64,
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
                        let expected = <$bid>::rounded(wide);
                        // Tiny inexact results acquire the destination quantum.
                        assert_eq!(value, expected, "{op:?}({a})");
                        let bits = expected.to_bits();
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

    /// Compare both sides of the scaling threshold and all quadrants
    /// against the original wide evaluation, including signed arguments.
    #[test]
    fn scaled_phase() {
        for (input, near) in [
            ("1.570796326793467", false),
            ("1.570796326793468", true),
            ("1.570796326796325", true),
            ("1.570796326796326", false),
            ("3.141592653589793", true),
            ("3.141592653589794", true),
            ("4.712388980384690", true),
            ("6.283185307179586", true),
        ] {
            let x = input.parse::<d64>().unwrap();
            assert_eq!(reduce(x.fields()).unwrap().2 <= AXIS_LIMIT, near);
            for a in [x, -x] {
                let (s, c) = a.try_sin_cos().unwrap();
                let (u, v) = Dpd64::from(a).try_sin_cos().unwrap();
                assert_eq!(s.to_bits(), u.to_bid_bits());
                assert_eq!(c.to_bits(), v.to_bid_bits());
                for (op, value) in [
                    (Trig::Sin, a.try_sin().unwrap()),
                    (Trig::Cos, a.try_cos().unwrap()),
                    (Trig::Tan, a.try_tan().unwrap()),
                ] {
                    let Output::Finite(wide) = elementary::trig(op, a.fields().into()) else {
                        panic!("expected a finite result");
                    };
                    assert_eq!(value.to_bits(), d64::rounded(wide).to_bits(), "{op:?}({a})");
                    if op != Trig::Tan {
                        let paired = if op == Trig::Sin { s } else { c };
                        assert_eq!(paired.to_bits(), value.to_bits());
                    }
                }
            }
        }
        // Too little information to determine a quotient.
        assert!(near_axis(false, 1, 16, true).is_none());
        assert!(near_axis(true, 0, 16, false).is_none());
    }

    /// The last decimal place changes the sign across π/2. These
    /// inputs can resolve the small denominator using the scaled phase.
    #[test]
    fn quadrant_boundary() {
        for (x, y) in [
            ("1.570796326794896", "1614905391523416"),
            ("1.570796326794897", "-2626266436731868"),
        ] {
            let a = x.parse::<d64>().unwrap();
            assert!(try_sin_cos(a.fields(), 16).is_some());
            assert!(try_trig(Trig::Tan, a.fields(), 16).is_some());
            assert_eq!(a.try_tan().unwrap(), y.parse::<d64>().unwrap());
            assert_eq!((-a).try_tan().unwrap(), -y.parse::<d64>().unwrap());
        }
    }
}
