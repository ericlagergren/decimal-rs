//! GDA subset arithmetic. This interface keeps its operand rounding and
//! handling of zeros separate from ordinary extended arithmetic.

use crate::{Context, Decimal, Status};

/// An operation in the simplified GDA dialect (`extended: 0`).
#[derive(Copy, Clone, Debug)]
pub enum Simplified<'a> {
    /// Absolute value.
    Abs(&'a Decimal),
    /// Unary plus.
    Plus(&'a Decimal),
    /// Unary minus.
    Minus(&'a Decimal),
    /// Addition.
    Add(&'a Decimal, &'a Decimal),
    /// Subtraction.
    Sub(&'a Decimal, &'a Decimal),
    /// Multiplication.
    Mul(&'a Decimal, &'a Decimal),
    /// Division.
    Div(&'a Decimal, &'a Decimal),
    /// Integer division.
    DivInt(&'a Decimal, &'a Decimal),
    /// Truncating remainder.
    Rem(&'a Decimal, &'a Decimal),
    /// Nearest remainder.
    RemNear(&'a Decimal, &'a Decimal),
    /// Exponentiation.
    Pow(&'a Decimal, &'a Decimal),
    /// Square root.
    Sqrt(&'a Decimal),
    /// Exponential.
    Exp(&'a Decimal),
    /// Natural logarithm.
    Ln(&'a Decimal),
    /// Base ten logarithm.
    Log10(&'a Decimal),
    /// Maximum.
    Max(&'a Decimal, &'a Decimal),
    /// Minimum.
    Min(&'a Decimal, &'a Decimal),
    /// Numerical comparison.
    Compare(&'a Decimal, &'a Decimal),
    /// Total comparison.
    CompareTotal(&'a Decimal, &'a Decimal),
    /// Quantize to the second operand's exponent.
    Quantize(&'a Decimal, &'a Decimal),
    /// Set the exponent to the second operand. A fractional exponent
    /// signals InvalidOperation before operand rounding. Contexts with
    /// [decNumber limits](Context::with_math_limits) also report operand
    /// rounding conditions as required by the GDA subset.
    Rescale(&'a Decimal, &'a Decimal),
    /// Round to integer.
    Integral(&'a Decimal),
    /// Remove trailing zeros.
    Reduce(&'a Decimal),
    /// Trim fractional zeros.
    Trim(&'a Decimal),
    /// Compare exponents.
    SameQuantum(&'a Decimal, &'a Decimal),
    /// Fused multiply-add is invalid in this dialect.
    Fma(&'a Decimal, &'a Decimal, &'a Decimal),
}

impl Context {
    /// Parses a finite simplified decimal. Zero has no sign or exponent.
    pub fn parse_simplified(&mut self, text: &str) -> Decimal {
        let Some(x) = Decimal::scan(text).ok().filter(Decimal::is_finite) else {
            self.raise(Status::CONVERSION_SYNTAX);
            return self.invalid();
        };
        if x.is_zero() {
            return Decimal::ZERO;
        }
        let mut work = Self {
            flags: Status::EMPTY,
            ..*self
        };
        let z = work.round(&x);
        self.subset_result(work, z, false, false)
    }

    /// Apply subset underflow and zero rules to an extended result.
    fn subset_result(
        &mut self,
        mut work: Self,
        mut z: Decimal,
        integer: bool,
        quantum: bool,
    ) -> Decimal {
        if work.flags.contains(Status::SUBNORMAL) {
            work.flags = (work.flags & !Status::CLAMPED)
                | Status::UNDERFLOW
                | Status::INEXACT
                | Status::ROUNDED;
            z = Decimal::ZERO;
        }
        self.raise(work.flags);
        if z.is_zero() {
            return if quantum {
                z.with_sign(false)
            } else {
                Decimal::ZERO
            };
        }
        if integer && z.is_finite() && z.exp > 0 && z.adjusted() < self.p as i64 {
            z.coeff = z.coeff.scale(z.exp as usize);
            z.exp = 0;
        }
        z
    }

    /// Round an input first, signaling LostDigits when significant digits
    /// disappear.
    fn subset_operand(&mut self, x: &Decimal) -> Decimal {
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
            self.raise(Status::OVERFLOW);
            work.flags |= Status::INEXACT;
        }
        if work.flags.contains(Status::INEXACT) {
            self.raise(Status::LOST_DIGITS);
        }
        self.raise(work.flags);
        z
    }

    /// X3.274 counts from the leading position of the larger operand,
    /// even after cancellation. Retain extra digits with round-for-reround
    /// so the final quantization sees which side of a midpoint applies.
    fn subset_add(&mut self, a: &Decimal, b: &Decimal) -> Decimal {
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

    /// The simplified integer-power algorithm rounds its accumulator after
    /// each multiply and takes the reciprocal only after exponentiation.
    fn subset_pow(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        if y.is_zero() {
            return Decimal::ONE;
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
            self.raise(Status::OVERFLOW);
            return Decimal::NAN;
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
            z = work.div(&Decimal::ONE, &z);
        }
        self.raise(work.flags);
        self.round(&z).trim()
    }

    /// Performs a simplified operation, accumulating conditions in this context.
    /// Check the status before consuming results of exceptional operations.
    pub fn simplified(&mut self, op: Simplified<'_>) -> Decimal {
        let mut c = Self {
            flags: Status::EMPTY,
            ..*self
        };
        let mut arg = |x: &Decimal| self.subset_operand(x);
        let z = match op {
            Simplified::Add(x, y) | Simplified::Sub(x, y) => {
                let (a, b) = (arg(x), arg(y));
                let b = if matches!(op, Simplified::Sub(..)) {
                    -b
                } else {
                    b
                };
                c.subset_add(&a, &b)
            }
            Simplified::Abs(x) => c.abs(&arg(x)),
            Simplified::Plus(x) => c.plus(&arg(x)),
            Simplified::Minus(x) => c.minus(&arg(x)),
            Simplified::Mul(x, y) => c.mul(&arg(x), &arg(y)),
            Simplified::Div(x, y) => c.div(&arg(x), &arg(y)).trim(),
            Simplified::DivInt(x, y) => c.div_int(&arg(x), &arg(y)),
            Simplified::Rem(x, y) => c.rem(&arg(x), &arg(y)),
            Simplified::RemNear(x, y) => c.rem_near(&arg(x), &arg(y)),
            Simplified::Pow(x, y) => c.subset_pow(&arg(x), &arg(y)),
            Simplified::Exp(x) => c.exp(&arg(x)),
            // The older subset dialect checks its eight-digit precision
            // ceiling before testing the logarithm's domain.
            Simplified::Ln(_) | Simplified::Log10(_) if c.restricted && c.p > 99_999_999 => {
                c.raise(Status::INVALID_CONTEXT);
                c.invalid()
            }
            Simplified::Ln(x) | Simplified::Log10(x) if x.is_zero() => c.invalid(),
            Simplified::Ln(x) | Simplified::Log10(x) => {
                let a = arg(x);
                if c.restricted && a.adjusted() > 999_999 && x.adjusted() <= 999_999 {
                    c.raise(Status::OVERFLOW);
                    Decimal::NAN
                } else if matches!(op, Simplified::Ln(_)) {
                    c.ln(&a)
                } else {
                    c.log10(&a)
                }
            }
            Simplified::Sqrt(x) => c.sqrt(&arg(x)),
            Simplified::Max(x, y) | Simplified::Min(x, y) => {
                let (a, b) = (arg(x), arg(y));
                if a == b {
                    c.round(&a)
                } else if matches!(op, Simplified::Max(..)) {
                    c.max(&a, &b)
                } else {
                    c.min(&a, &b)
                }
            }
            Simplified::Compare(x, y) => c.compare(&arg(x), &arg(y)),
            Simplified::CompareTotal(x, y) => Decimal::from(arg(x).total_cmp(&arg(y)) as i8),
            Simplified::Quantize(x, y) => {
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
            Simplified::Rescale(x, y) if !y.is_integer() => {
                // GDA res394 and res397–399 require the input flags even
                // when rounding would have made the exponent integral.
                if c.restricted {
                    let _ = arg(x);
                    let _ = arg(y);
                }
                c.invalid()
            }
            Simplified::Rescale(x, y) => c.rescale(&arg(x), &arg(y)),
            Simplified::Integral(x) => c.integral_value(&arg(x)),
            Simplified::Reduce(x) => c.reduce(&arg(x)),
            Simplified::Trim(x) => x.trim(),
            Simplified::SameQuantum(x, y) => Decimal::from(u8::from(x.same_quantum(y))),
            Simplified::Fma(..) => c.invalid(),
        };
        let quantum = matches!(op, Simplified::Quantize(..) | Simplified::Rescale(..));
        let integer = !quantum
            && !matches!(
                op,
                Simplified::Reduce(..)
                    | Simplified::Trim(..)
                    | Simplified::Sqrt(..)
                    | Simplified::Integral(..)
            );
        // Only underflow to zero in the extended accumulator clamps.
        // Subsequent hard underflow at the requested precision does not.
        if let Simplified::Exp(x) = op
            && c.flags.contains(Status::CLAMPED)
        {
            let h = (x.adjusted() + 1 + i64::from(x.precision() > 8)).clamp(0, 8) as usize;
            let mut acc = Self {
                p: c.p.max(x.precision()) + h + 2,
                flags: Status::EMPTY,
                ..c
            };
            if acc.exp(x).is_zero() {
                self.raise(Status::CLAMPED);
            }
        }
        self.subset_result(c, z, integer, quantum)
    }
}
