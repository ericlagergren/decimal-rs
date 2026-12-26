//! Decimal floating point with a binary integer coefficient (BID).
//!
//! Use [`Bid32`], [`Bid64`] or [`Bid128`] for IEEE 754 decimal interchange.
//! [`Bid96`] and [`Bid256`] extend the layout to 25 and 70 significant digits.
//! The short names [`crate::d32`] through [`crate::d256`] denote the same types.
//!
//! Operators use the precision of the word and round to nearest with ties
//! to even. A `*_round` method lets you choose a direction and inspect the
//! [`Status`](crate::Status) of that one operation. To accumulate flags across
//! several operations, use [`crate::InterchangeContext`].
//!
//! ```
//! use numkit::{Bid32, Rounding, Status, dec};
//!
//! let three = dec!(3 as Bid32);
//! let (lo, flags) = Bid32::ONE.div_round(three, Rounding::Floor);
//! let (hi, _) = Bid32::ONE.div_round(three, Rounding::Ceiling);
//! assert_eq!(lo.to_string(), "0.3333333");
//! assert_eq!(hi.to_string(), "0.3333334");
//! assert!(flags.contains(Status::INEXACT));
//! ```
//!
//! # Read a wire value
//!
//! [`Bid64::from_bits`] interprets a BID word as supplied. Use
//! [`Bid64::from_dpd_bits`] for [densely packed input](crate::dpd).
//! [`Bid64::to_bits`] returns the stored word, while [`Bid64::to_bid_bits`]
//! produces a canonical encoding. Choose an explicit byte order for transport.

#[doc(inline)]
pub use crate::interchange::{Bid32, Bid64, Bid96, Bid128, Bid256};
