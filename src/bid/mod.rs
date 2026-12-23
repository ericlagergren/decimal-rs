//! Binary integer decimal (BID) interchange values.
//!
//! Operators round to nearest with ties to even. The
//! `*_round` methods also return the raised [`Status`](crate::Status) flags.
//! Use [`Decimal64::from_bits`] for a raw BID word and
//! [`Decimal64::from_dpd_bits`] for a DPD word.
//!
//! # Examples
//!
//! ```
//! use decimal::{d64, Rounding, Status};
//!
//! let x: d64 = "12.30".parse()?;
//! let bits = x.to_dpd_bits();
//! assert_eq!(d64::from_dpd_bits(bits).to_string(), "12.30");
//!
//! let (quotient, flags) = x.div_round(d64::ZERO, Rounding::HalfEven);
//! assert!(quotient.is_infinite());
//! assert_eq!(flags, Status::DIVISION_BY_ZERO);
//! # Ok::<(), decimal::ParseError>(())
//! ```

/// IEEE decimal32 with a binary integer coefficient.
pub use Decimal32 as Bid32;
/// IEEE decimal64 with a binary integer coefficient.
pub use Decimal64 as Bid64;
/// IEEE decimal128 with a binary integer coefficient.
pub use Decimal128 as Bid128;

#[doc(inline)]
pub use crate::interchange::{Decimal32, Decimal64, Decimal128};
