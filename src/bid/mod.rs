//! Binary integer decimal (BID) interchange values.
//!
//! Operators round to nearest with ties to even. The
//! `*_round` methods also return the raised [`Status`](crate::Status) flags.
//! Use [`Bid64::from_bits`] for a raw BID word and
//! [`Bid64::from_dpd_bits`] for a DPD word.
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

#[doc(inline)]
pub use crate::interchange::{Bid32, Bid64, Bid96, Bid128, Bid256};
