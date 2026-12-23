//! GDA subset arithmetic. This interface keeps its operand rounding and
//! handling of zeros separate from ordinary extended arithmetic.
use crate::{Context, Decimal as D, Status as S};

/// An operation in the simplified GDA dialect (`extended: 0`).
#[derive(Clone, Copy, Debug)]
pub enum Simplified<'a> {
    /// Absolute value.
    Abs(&'a D),
    /// Unary plus.
    Plus(&'a D),
    /// Unary minus.
    Minus(&'a D),
    /// Addition.
    Add(&'a D, &'a D),
    /// Subtraction.
    Sub(&'a D, &'a D),
    /// Multiplication.
    Mul(&'a D, &'a D),
    /// Division.
    Div(&'a D, &'a D),
    /// Integer division.
    DivInt(&'a D, &'a D),
    /// Truncating remainder.
    Rem(&'a D, &'a D),
    /// Nearest remainder.
    RemNear(&'a D, &'a D),
    /// Exponentiation.
    Pow(&'a D, &'a D),
    /// Square root.
    Sqrt(&'a D),
    /// Exponential.
    Exp(&'a D),
    /// Natural logarithm.
    Ln(&'a D),
    /// Base ten logarithm.
    Log10(&'a D),
    /// Maximum.
    Max(&'a D, &'a D),
    /// Minimum.
    Min(&'a D, &'a D),
    /// Numerical comparison.
    Compare(&'a D, &'a D),
    /// Total comparison.
    CompareTotal(&'a D, &'a D),
    /// Quantize to the second operand's exponent.
    Quantize(&'a D, &'a D),
    /// Set the exponent to the second operand.
    Rescale(&'a D, &'a D),
    /// Round to integer.
    Integral(&'a D),
    /// Remove trailing zeros.
    Reduce(&'a D),
    /// Trim fractional zeros.
    Trim(&'a D),
    /// Compare exponents.
    SameQuantum(&'a D, &'a D),
    /// Fused multiply-add is invalid in this dialect.
    Fma(&'a D, &'a D, &'a D),
}

impl Context {
    /// Parses a finite simplified decimal. Zero has no sign or exponent.
    pub fn parse_simplified(&mut self, text: &str) -> D {
        let Ok(x) = text.parse::<D>() else {
            self.raise(S::CONVERSION_SYNTAX);
            return D::NAN;
        };
        if !x.is_finite() {
            self.raise(S::CONVERSION_SYNTAX);
            return D::NAN;
        }
        if x.is_zero() {
            return D::ZERO;
        }
        let mut work = Self {
            flags: S::EMPTY,
            ..*self
        };
        let z = work.round(&x);
        self.subset_result(work, z, false, false)
    }

    fn subset_result(&mut self, mut work: Self, mut z: D, integer: bool, quantum: bool) -> D {
        if work.flags.contains(S::SUBNORMAL) {
            work.flags = (work.flags & !S::CLAMPED) | S::UNDERFLOW | S::INEXACT | S::ROUNDED;
            z = D::ZERO;
        }
        self.raise(work.flags);
        if z.is_zero() {
            return if quantum { z.with_sign(false) } else { D::ZERO };
        }
        if integer && z.is_finite() && z.exp > 0 && z.adjusted() < self.p as i64 {
            z.coeff = z.coeff.scale(z.exp as usize);
            z.exp = 0;
        }
        z
    }
    fn subset_operand(&mut self, x: &D) -> D {
        if x.precision() <= self.p {
            return x.clone();
        }
        let mut work = Self {
            p: self.p,
            rounding: self.rounding,
            ..Self::DEFAULT
        };
        let z = work.round(x);
        if z.adjusted() > self.emax && x.adjusted() <= self.emax {
            self.raise(S::OVERFLOW);
            work.flags |= S::INEXACT;
        }
        if work.flags.contains(S::INEXACT) {
            self.raise(S::LOST_DIGITS);
        }
        self.raise(work.flags);
        z
    }
    // X3.274 counts from the leading position of the larger operand,
    // even after cancellation. Retain extra digits with round-for-reround
    // so the final quantization sees which side of a midpoint applies.
    fn subset_add(&mut self, a: &D, b: &D) -> D {
        if a.is_zero() {
            return self.round(b);
        }
        if b.is_zero() {
            return self.round(a);
        }
        let target = a.adjusted().max(b.adjusted()) - self.p as i64 + 1;
        if a.neg == b.neg || a.exp.min(b.exp) >= target || target < self.emin || target > self.emax
        {
            return self.add(a, b);
        }
        let mut wide = Self {
            p: self.p + 2,
            rounding: crate::Rounding::ZeroFiveUp,
            ..Self::DEFAULT
        };
        let z = wide.add(a, b);
        self.raise(wide.flags);
        if z.exp < target {
            self.quantize(&z, -target)
        } else {
            self.round(&z)
        }
    }
    // The simplified integer-power algorithm rounds its accumulator after
    // each multiply and takes the reciprocal only after exponentiation.
    fn subset_pow(&mut self, x: &D, y: &D) -> D {
        if y.is_zero() {
            return D::ONE;
        }
        if x.is_zero() && y.neg {
            return self.invalid();
        }
        let Ok(n) = i32::try_from(y) else {
            return self.pow(x, y).trim();
        };
        if !(-1_999_999_997..=999_999_999).contains(&n) {
            return self.pow(x, y).trim();
        }
        let magnitude = n.unsigned_abs();
        let p = self.p + magnitude.ilog10() as usize + 2;
        if p > 999_999_999 {
            self.raise(S::OVERFLOW);
            return D::NAN;
        }
        let mut work = Self { p, ..Self::DEFAULT };
        let mut z = x.clone();
        for bit in (0..magnitude.ilog2()).rev() {
            z = work.mul(&z, &z);
            if magnitude & (1 << bit) != 0 {
                z = work.mul(&z, x);
            }
        }
        if n < 0 {
            z = work.div(&D::ONE, &z);
        }
        self.raise(work.flags);
        self.round(&z).trim()
    }

    /// Performs a simplified operation, accumulating conditions in this context.
    /// Check the status before consuming results of exceptional operations.
    pub fn simplified(&mut self, op: Simplified<'_>) -> D {
        use Simplified::*;
        let mut c = Self {
            flags: S::EMPTY,
            ..*self
        };
        let mut arg = |x: &D| self.subset_operand(x);
        let z = match op {
            Add(x, y) | Sub(x, y) => {
                let (a, b) = (arg(x), arg(y));
                let b = if matches!(op, Sub(..)) { -b } else { b };
                c.subset_add(&a, &b)
            }
            Abs(x) => c.abs(&arg(x)),
            Plus(x) => c.plus(&arg(x)),
            Minus(x) => c.minus(&arg(x)),
            Mul(x, y) => c.mul(&arg(x), &arg(y)),
            Div(x, y) => c.div(&arg(x), &arg(y)).trim(),
            DivInt(x, y) => c.div_int(&arg(x), &arg(y)),
            Rem(x, y) => c.rem(&arg(x), &arg(y)),
            RemNear(x, y) => c.rem_near(&arg(x), &arg(y)),
            Pow(x, y) => c.subset_pow(&arg(x), &arg(y)),
            Exp(x) => c.exp(&arg(x)),
            // The older subset dialect checks its eight-digit precision
            // ceiling before testing the logarithm's domain.
            Ln(_) | Log10(_) if c.restricted && c.p > 99_999_999 => {
                c.raise(S::INVALID_CONTEXT);
                D::NAN
            }
            Ln(x) | Log10(x) if x.is_zero() => c.invalid(),
            Ln(x) | Log10(x) => {
                let a = arg(x);
                if c.restricted && a.adjusted() > 999_999 && x.adjusted() <= 999_999 {
                    c.raise(S::OVERFLOW);
                    D::NAN
                } else if matches!(op, Ln(_)) {
                    c.ln(&a)
                } else {
                    c.log10(&a)
                }
            }
            Sqrt(x) => c.sqrt(&arg(x)),
            Max(x, y) | Min(x, y) => {
                let (a, b) = (arg(x), arg(y));
                if a == b {
                    c.round(&a)
                } else if matches!(op, Max(..)) {
                    c.max(&a, &b)
                } else {
                    c.min(&a, &b)
                }
            }
            Compare(x, y) => c.compare(&arg(x), &arg(y)),
            CompareTotal(x, y) => D::from(arg(x).total_cmp(&arg(y)) as i8),
            Quantize(x, y) => {
                let (a, b) = (arg(x), arg(y));
                let e = if b.adjusted() < -999_999_999 {
                    0
                } else {
                    b.exp
                };
                if e < c.emin {
                    c.invalid()
                } else {
                    c.quantize(&a, -e)
                }
            }
            Rescale(x, y) => {
                let (a, b) = (arg(x), arg(y));
                if !y.is_integer() {
                    c.invalid()
                } else {
                    c.rescale(&a, &b)
                }
            }
            Integral(x) => c.integral_value(&arg(x)),
            Reduce(x) => c.reduce(&arg(x)),
            Trim(x) => x.trim(),
            SameQuantum(x, y) => D::from(u8::from(x.same_quantum(y))),
            Fma(..) => c.invalid(),
        };
        let quantum = matches!(op, Quantize(..) | Rescale(..));
        let integer = !quantum && !matches!(op, Reduce(..) | Trim(..) | Sqrt(..) | Integral(..));
        // Only underflow to zero in the extended accumulator clamps.
        // Subsequent hard underflow at the requested precision does not.
        if let Exp(x) = op {
            if c.flags.contains(S::CLAMPED) {
                let h = (x.adjusted() + 1 + i64::from(x.precision() > 8)).clamp(0, 8) as usize;
                let mut acc = Self {
                    p: c.p.max(x.precision()) + h + 2,
                    flags: S::EMPTY,
                    ..c
                };
                if acc.exp(x).is_zero() {
                    self.raise(S::CLAMPED);
                }
            }
        }
        self.subset_result(c, z, integer, quantum)
    }
}
