//! Series enclosures include both truncation and arithmetic error.
//!
//! Reduce exponential and trigonometric arguments to magnitude at most one
//! half with up to 32 halvings. Logarithms allow up to 64 square roots.
//! Account for the remainder before undoing reduction so the restored
//! interval still encloses the exact value.

use numkit::{Context, Decimal};

use crate::{Bounds, RealError};

/// Exact integer constant.
fn point(n: u32) -> Result<Bounds, RealError> {
    Ok(Bounds::singleton(Decimal::from(n))?)
}

/// Every series below is evaluated on |x| <= 1/2. After the first omitted
/// term each successive absolute term is at most half its predecessor.
/// Thus twice the maximum absolute endpoint bounds the entire omitted
/// tail. The precision test only decides when to stop, never the error bound.
fn tail(term: &Bounds, cx: &mut Context) -> Result<Option<Bounds>, RealError> {
    let (lo, hi) = term.as_bounds();
    let r = if lo.total_cmp_abs(hi).is_gt() {
        lo.abs()
    } else {
        hi.abs()
    };
    if !r.is_zero() && r.adjusted() >= -(cx.precision() as i64) {
        return Ok(None);
    }
    let error = Bounds::new(-&r, r)?;
    Ok(Some(error.add_with(&error, cx)?))
}

/// Allow slightly more than the 3.322 terms per digit required by the
/// slowest geometric majorant. Precision is bounded by numkit::MAX_PRECISION.
fn terms(cx: &Context) -> u32 {
    4 * cx.precision() as u32 + 8
}

const HALF: Decimal = Decimal::new(5, 1);

fn reduced(x: &Bounds) -> bool {
    let (lo, hi) = x.as_bounds();
    *lo >= -HALF && *hi <= HALF
}

/// atan (alternating) or atanh (same sign) via the odd powers of x.
fn odd_series(x: &Bounds, alternating: bool, cx: &mut Context) -> Result<Bounds, RealError> {
    if !reduced(x) {
        return Err(RealError::Unresolved);
    }
    let mut step = x.square_with(cx)?;
    if alternating {
        step = step.try_neg()?;
    }
    let mut power = x.clone();
    let mut sum = x.clone();
    for j in 1..=terms(cx) {
        power = power.mul_with(&step, cx)?;
        let term = power.div_with(&point(2 * j + 1)?, cx)?;
        if let Some(error) = tail(&term, cx)? {
            return Ok(sum.add_with(&error, cx)?);
        }
        sum = sum.add_with(&term, cx)?;
    }
    Err(RealError::Limit)
}

/// Machin's identity, pi = 16 atan(1/5) - 4 atan(1/239).
pub(crate) fn pi(cx: &mut Context) -> Result<Bounds, RealError> {
    let a = odd_series(&point(1)?.div_with(&point(5)?, cx)?, true, cx)?;
    let b = odd_series(&point(1)?.div_with(&point(239)?, cx)?, true, cx)?;
    Ok(a.mul_with(&point(16)?, cx)?
        .sub_with(&b.mul_with(&point(4)?, cx)?, cx)?)
}

/// Apply log(y) = 2 atanh((y-1)/(y+1)) after repeated square roots.
pub(crate) fn ln(x: &Bounds, cx: &mut Context) -> Result<Bounds, RealError> {
    let (lo, hi) = x.as_bounds();
    if *hi <= Decimal::ZERO {
        return Err(RealError::Domain);
    }
    if *lo <= Decimal::ZERO {
        return Err(RealError::Unresolved);
    }
    let mut y = x.clone();
    let one = point(1)?;
    let two = point(2)?;
    for n in 0..=64 {
        let (a, b) = y.as_bounds();
        if *a >= HALF && *b <= Decimal::new(15, 1) {
            let z = y.sub_with(&one, cx)?.div_with(&y.add_with(&one, cx)?, cx)?;
            let mut result = odd_series(&z, false, cx)?.mul_with(&two, cx)?;
            for _ in 0..n {
                result = result.mul_with(&two, cx)?;
            }
            return Ok(result);
        }
        if n < 64 {
            y = y.sqrt_with(cx)?;
        }
    }
    Err(RealError::Limit)
}

/// Reduce to [-1/2,1/2] without dividing by an approximate irrational.
fn halve(x: &Bounds, cx: &mut Context) -> Result<(Bounds, u32), RealError> {
    let mut y = x.clone();
    let two = point(2)?;
    for n in 0..=32 {
        if reduced(&y) {
            return Ok((y, n));
        }
        if n < 32 {
            y = y.div_with(&two, cx)?;
        }
    }
    // Cancellation can make a coarse interval straddle an argument limit.
    let (lo, hi) = y.as_bounds();
    if *lo > HALF || *hi < -HALF {
        Err(RealError::Limit)
    } else {
        Err(RealError::Unresolved)
    }
}

/// Exponential Taylor series followed by repeated squaring.
pub(crate) fn exp(x: &Bounds, cx: &mut Context) -> Result<Bounds, RealError> {
    let (y, halves) = halve(x, cx)?;
    let mut term = point(1)?;
    let mut sum = term.clone();
    for n in 1..=terms(cx) {
        term = term.mul_with(&y, cx)?.div_with(&point(n)?, cx)?;
        if let Some(error) = tail(&term, cx)? {
            sum = sum.add_with(&error, cx)?;
            for _ in 0..halves {
                sum = sum.square_with(cx)?;
            }
            return Ok(sum);
        }
        sum = sum.add_with(&term, cx)?;
    }
    Err(RealError::Limit)
}

/// Split the series of exp(i*y) into real and imaginary parts. The
/// absolute exponential tail bounds both components. Restore the
/// original argument with sin(2y) = 2sc and cos(2y) = 2c² - 1.
fn sin_cos(x: &Bounds, cx: &mut Context) -> Result<(Bounds, Bounds), RealError> {
    let (y, halves) = halve(x, cx)?;
    let mut term = point(1)?;
    let mut s = point(0)?;
    let mut c = term.clone();
    for n in 1..=terms(cx) {
        term = term.mul_with(&y, cx)?.div_with(&point(n)?, cx)?;
        if let Some(error) = tail(&term, cx)? {
            s = s.add_with(&error, cx)?;
            c = c.add_with(&error, cx)?;
            for _ in 0..halves {
                let sc = s.mul_with(&c, cx)?;
                s = sc.add_with(&sc, cx)?;
                let cc = c.square_with(cx)?;
                c = cc.add_with(&cc, cx)?.sub_with(&point(1)?, cx)?;
            }
            return Ok((s, c));
        }
        match n % 4 {
            1 => s = s.add_with(&term, cx)?,
            2 => c = c.sub_with(&term, cx)?,
            3 => s = s.sub_with(&term, cx)?,
            _ => c = c.add_with(&term, cx)?,
        }
    }
    Err(RealError::Limit)
}

/// Sine of an argument in radians.
pub(crate) fn sin(x: &Bounds, cx: &mut Context) -> Result<Bounds, RealError> {
    Ok(sin_cos(x, cx)?.0)
}

/// Cosine of an argument in radians.
pub(crate) fn cos(x: &Bounds, cx: &mut Context) -> Result<Bounds, RealError> {
    Ok(sin_cos(x, cx)?.1)
}
