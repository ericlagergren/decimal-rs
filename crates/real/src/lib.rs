//! Experimental real arithmetic with inclusive decimal bounds.
//!
//! [`Real`] builds lazy expressions from integers, decimals, rationals and
//! quadratic surds. [`Real::enclose`] computes bounds to a requested absolute
//! width. [`Real::enclose_with_limit`] also limits the working precision.
//!
//! This crate requires `alloc` and works without `std`.
#![no_std]

extern crate alloc;

use alloc::{collections::BTreeMap, rc::Rc, vec, vec::Vec};
use core::{
    fmt,
    iter::{Product, Sum},
    ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Sub, SubAssign},
};

use numkit::{Context, ConversionError, Decimal, Interval, QuadraticSurd, Rational, Rounding};

mod series;

/// Finite inclusive decimal bounds.
pub type Bounds = Interval<Decimal>;

/// Evaluation failed to establish an enclosure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RealError {
    /// The expression is provably outside the operation's domain.
    Domain,
    /// A narrower interval is required to certify the result.
    Unresolved,
    /// The expression exceeds an implementation limit.
    Limit,
    /// A decimal operation failed.
    Arithmetic(ConversionError),
}

impl From<ConversionError> for RealError {
    fn from(e: ConversionError) -> Self {
        Self::Arithmetic(e)
    }
}

impl fmt::Display for RealError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Domain => "outside the real domain",
            Self::Unresolved => "precision exhausted before the result could be enclosed",
            Self::Limit => "real expression or argument exceeds implementation limits",
            Self::Arithmetic(e) => return e.fmt(f),
        })
    }
}

impl core::error::Error for RealError {}

/// A real-valued source that supplies closed, outward-rounded bounds.
pub trait ComputableReal {
    /// Return bounds with absolute width at most `10^(-digits)`.
    ///
    /// # Errors
    ///
    /// Evaluation may fail at domain boundaries or exhaust its working precision.
    fn enclose(&self, digits: usize) -> Result<Bounds, RealError>;
}

/// A lazy expression over exact inputs. Cloning shares subexpressions.
/// Each evaluation pass computes a shared node only once. Up to 256 nested
/// operations are supported. Errors are reported during evaluation.
///
/// ```
/// use numkit_real::Real;
/// let x = Real::from(2).sqrt();
/// assert_eq!(x.enclose(5)?.to_string(), "[1.41421, 1.41422]");
/// assert!(!x.enclose(100)?.is_singleton());
/// # Ok::<(), numkit_real::RealError>(())
/// ```
#[derive(Clone)]
#[must_use]
pub struct Real {
    node: Rc<Node>,
    depth: usize,
}

impl fmt::Debug for Real {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Real")
            .field("depth", &self.depth)
            .finish_non_exhaustive()
    }
}

type Unary = fn(&Bounds, &mut Context) -> Result<Bounds, RealError>;
type Binary = fn(&Bounds, &Bounds, &mut Context) -> Result<Bounds, RealError>;

enum Node {
    Number(Rational),
    Exact(Decimal),
    Surd(QuadraticSurd),
    Pi,
    Apply(Unary, Real),
    Combine(Binary, Real, Real),
    Limit,
}

impl From<i32> for Real {
    fn from(x: i32) -> Self {
        Rational::from_integer(i128::from(x)).into()
    }
}

impl From<Rational> for Real {
    fn from(x: Rational) -> Self {
        Self::new(Node::Number(x), 0)
    }
}

impl From<QuadraticSurd> for Real {
    fn from(x: QuadraticSurd) -> Self {
        Self::new(Node::Surd(x), 0)
    }
}

impl TryFrom<Decimal> for Real {
    type Error = ConversionError;
    fn try_from(x: Decimal) -> Result<Self, ConversionError> {
        if x.is_finite() {
            Ok(Self::new(Node::Exact(x), 0))
        } else {
            Err(ConversionError::NonFinite)
        }
    }
}

impl Real {
    fn new(node: Node, depth: usize) -> Self {
        // Also bound the depth of recursive Rc destruction.
        Self {
            node: Rc::new(if depth > 256 { Node::Limit } else { node }),
            depth,
        }
    }

    fn unary(self, op: Unary) -> Self {
        let depth = self.depth + 1;
        Self::new(Node::Apply(op, self), depth)
    }

    fn binary(self, rhs: Self, op: Binary) -> Self {
        let depth = self.depth.max(rhs.depth) + 1;
        Self::new(Node::Combine(op, self, rhs), depth)
    }

    /// The circle constant.
    pub fn pi() -> Self {
        Self::new(Node::Pi, 0)
    }

    /// Euler's number.
    pub fn e() -> Self {
        Self::from(1).exp()
    }

    /// Principal real square root.
    pub fn sqrt(self) -> Self {
        self.unary(|x, cx| {
            let (lo, hi) = x.as_bounds();
            if hi < &Decimal::ZERO {
                return Err(RealError::Domain);
            }
            if lo < &Decimal::ZERO {
                return Err(RealError::Unresolved);
            }
            Ok(x.sqrt_with(cx)?)
        })
    }

    /// Natural exponential.
    pub fn exp(self) -> Self {
        self.unary(series::exp)
    }

    /// Natural logarithm on positive inputs.
    pub fn ln(self) -> Self {
        self.unary(series::ln)
    }

    /// Sine in radians.
    pub fn sin(self) -> Self {
        self.unary(series::sin)
    }

    /// Cosine in radians.
    pub fn cos(self) -> Self {
        self.unary(series::cos)
    }

    /// Obtain bounds with absolute width at most `10^(-digits)`, using at most
    /// 4096 working digits. Prefer the requested decimal grid when possible.
    ///
    /// # Errors
    ///
    /// See [Self::enclose_with_limit].
    ///
    /// # Examples
    ///
    /// ```
    /// use numkit_real::{Real, RealError};
    ///
    /// let root = Real::from(2).sqrt();
    /// let diagonal = root.clone() + root;
    /// assert_eq!(diagonal.enclose(3)?.to_string(), "[2.828, 2.829]");
    /// assert_eq!(Real::from(-1).sqrt().enclose(3), Err(RealError::Domain));
    /// # Ok::<(), RealError>(())
    /// ```
    pub fn enclose(&self, digits: usize) -> Result<Bounds, RealError> {
        self.enclose_with_limit(digits, 4096)
    }

    /// Adaptively increase working precision up to `limit` significant digits.
    /// Use a trusted limit in `1..=numkit::MAX_PRECISION`. Memory and runtime
    /// grow with precision.
    ///
    /// # Errors
    ///
    /// Returns [RealError::Domain] for proven domain errors and
    /// [RealError::Unresolved] if the last enclosure is too wide or a domain
    /// decision is inconclusive. Invalid precision or resource limits and
    /// underlying arithmetic errors are also reported.
    pub fn enclose_with_limit(&self, digits: usize, limit: usize) -> Result<Bounds, RealError> {
        let scale = i32::try_from(digits).map_err(|_| RealError::Limit)?;
        if digits > limit || Context::new(limit).is_err() {
            return Err(RealError::Limit);
        }
        let tolerance = Decimal::new(1, scale);
        let mut p = digits.saturating_add(16).min(limit);
        loop {
            let mut cx = Context::new(p).map_err(|_| RealError::Limit)?;
            match self.evaluate(&mut cx) {
                Ok(bounds) => {
                    if bounds.is_singleton() {
                        return Ok(bounds);
                    }
                    if bounds.width_with(&mut cx)? <= tolerance {
                        // Avoid needlessly long output, but preserve a finer interval
                        // if the expression straddles a decimal grid point.
                        let (lo, hi) = bounds.as_bounds();
                        let floor = cx
                            .with_rounding(Rounding::Floor)
                            .quantize(lo, i64::from(scale));
                        let ceil = cx
                            .with_rounding(Rounding::Ceiling)
                            .quantize(hi, i64::from(scale));
                        if let Ok(grid) = Bounds::new(floor, ceil)
                            && grid.width_with(&mut cx)? <= tolerance
                        {
                            return Ok(grid);
                        }
                        return Ok(bounds);
                    }
                }
                Err(RealError::Unresolved) => {}
                Err(e) => return Err(e),
            }
            if p == limit {
                return Err(RealError::Unresolved);
            }
            p = p.saturating_mul(2).min(limit);
        }
    }

    // Postorder traversal. All nodes stay alive under self throughout the pass,
    // so pointer identity is sufficient for sharing, without structural equality.
    fn evaluate(&self, cx: &mut Context) -> Result<Bounds, RealError> {
        let mut stack = vec![self];
        let mut results = BTreeMap::new();
        while let Some(x) = stack.pop() {
            let key = Rc::as_ptr(&x.node);
            if results.contains_key(&key) {
                continue;
            }
            let result = match x.node.as_ref() {
                Node::Number(r) => Bounds::from_rational(r, cx)?,
                Node::Exact(x) => Bounds::singleton(x.clone())?.round_with(cx)?,
                Node::Surd(q) => q.enclose(cx)?,
                Node::Pi => series::pi(cx)?,
                Node::Limit => return Err(RealError::Limit),
                Node::Apply(op, a) => {
                    let Some(y) = results.get(&Rc::as_ptr(&a.node)) else {
                        stack.extend([x, a]);
                        continue;
                    };
                    op(y, cx)?
                }
                Node::Combine(op, a, b) => {
                    let (Some(y), Some(z)) = (
                        results.get(&Rc::as_ptr(&a.node)),
                        results.get(&Rc::as_ptr(&b.node)),
                    ) else {
                        stack.extend([x, b, a]);
                        continue;
                    };
                    op(y, z, cx)?
                }
            };
            results.insert(key, result);
        }
        results
            .remove(&Rc::as_ptr(&self.node))
            .ok_or(RealError::Unresolved)
    }
}

impl ComputableReal for Real {
    fn enclose(&self, digits: usize) -> Result<Bounds, RealError> {
        self.enclose(digits)
    }
}

impl Add for Real {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        self.binary(rhs, |a, b, cx| Ok(a.add_with(b, cx)?))
    }
}

impl Sub for Real {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        self.binary(rhs, |a, b, cx| Ok(a.sub_with(b, cx)?))
    }
}

impl Mul for Real {
    type Output = Self;
    fn mul(self, rhs: Self) -> Self {
        self.binary(rhs, |a, b, cx| Ok(a.mul_with(b, cx)?))
    }
}

impl Div for Real {
    type Output = Self;
    fn div(self, rhs: Self) -> Self {
        self.binary(rhs, |a, b, cx| {
            if b.contains_zero() {
                return Err(if b.is_singleton() {
                    RealError::Domain
                } else {
                    RealError::Unresolved
                });
            }
            Ok(a.div_with(b, cx)?)
        })
    }
}

impl Neg for Real {
    type Output = Self;
    fn neg(self) -> Self {
        self.unary(|x, _| Ok(x.clone().try_neg()?))
    }
}

impl Neg for &Real {
    type Output = Real;
    fn neg(self) -> Real {
        -self.clone()
    }
}

/// Borrowed operands share their expressions.
macro_rules! forward {
    ($trait:ident, $name:ident, $assign:ident, $method:ident) => {
        impl $trait<&Self> for Real {
            type Output = Self;
            fn $name(self, rhs: &Self) -> Self {
                self.$name(rhs.clone())
            }
        }

        impl $trait<Real> for &Real {
            type Output = Real;
            fn $name(self, rhs: Real) -> Real {
                self.clone().$name(rhs)
            }
        }

        impl $trait for &Real {
            type Output = Real;
            fn $name(self, rhs: Self) -> Real {
                self.clone().$name(rhs.clone())
            }
        }

        impl $assign for Real {
            fn $method(&mut self, rhs: Self) {
                *self = self.clone().$name(rhs);
            }
        }

        impl $assign<&Self> for Real {
            fn $method(&mut self, rhs: &Self) {
                *self = self.clone().$name(rhs.clone());
            }
        }
    };
}
forward!(Add, add, AddAssign, add_assign);
forward!(Sub, sub, SubAssign, sub_assign);
forward!(Mul, mul, MulAssign, mul_assign);
forward!(Div, div, DivAssign, div_assign);

/// Combine neighbors in rounds. The depth grows with the logarithm of the
/// number of terms, while a left fold would soon reach the nesting limit.
fn balanced(terms: impl Iterator<Item = Real>, op: fn(Real, Real) -> Real) -> Option<Real> {
    let mut terms: Vec<_> = terms.collect();
    while terms.len() > 1 {
        let mut rest = terms.into_iter();
        let mut next = Vec::with_capacity(rest.len().div_ceil(2));
        while let Some(a) = rest.next() {
            next.push(match rest.next() {
                Some(b) => op(a, b),
                None => a,
            });
        }
        terms = next;
    }
    terms.pop()
}

impl Sum for Real {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        balanced(iter, Add::add).unwrap_or_else(|| Self::from(0))
    }
}

impl<'a> Sum<&'a Self> for Real {
    fn sum<I: Iterator<Item = &'a Self>>(iter: I) -> Self {
        iter.cloned().sum()
    }
}

impl Product for Real {
    fn product<I: Iterator<Item = Self>>(iter: I) -> Self {
        balanced(iter, Mul::mul).unwrap_or_else(|| Self::from(1))
    }
}

impl<'a> Product<&'a Self> for Real {
    fn product<I: Iterator<Item = &'a Self>>(iter: I) -> Self {
        iter.cloned().product()
    }
}
