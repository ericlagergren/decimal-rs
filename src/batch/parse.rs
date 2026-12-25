//! Parse borrowed fields with the same prefix contract as arithmetic.
use super::BatchError;
use crate::{ConversionError, Rounding, Status};

/// Exact and quantum-preserving modes have the same output shape for
/// every format. Only rounded interchange results carry status flags.
macro_rules! parsers {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? crate::$t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Parse each field exactly, permitting a change of exponent.
            ///
            /// # Errors
            ///
            /// Rejects a length mismatch or the first error from [Self::parse_exact].
            pub fn batch_parse_exact(fields: &[&str], out: &mut [Self]) -> Result<(), BatchError> {
                rows!(out; fields => s; Self::parse_exact(s))
            }

            /// [Self::batch_parse_exact] in a constant expression.
            ///
            /// # Errors
            ///
            /// Rejects a length mismatch or the first error from [Self::parse_exact].
            pub const fn const_batch_parse_exact(fields: &[&str], out: &mut [Self]) -> Result<(), BatchError> {
                rows!(out; fields => s; Self::const_parse_exact(s))
            }

            /// Parse without changing the value, exponent or sign of zero.
            ///
            /// # Errors
            ///
            /// Rejects a length mismatch or the first error from [Self::parse_quantum].
            pub fn batch_parse_quantum(fields: &[&str], out: &mut [Self]) -> Result<(), BatchError> {
                rows!(out; fields => s; Self::parse_quantum(s))
            }

            /// [Self::batch_parse_quantum] in a constant expression.
            ///
            /// # Errors
            ///
            /// Rejects a length mismatch or the first error from [Self::parse_quantum].
            pub const fn const_batch_parse_quantum(fields: &[&str], out: &mut [Self]) -> Result<(), BatchError> {
                rows!(out; fields => s; Self::const_parse_quantum(s))
            }

            parsers!(@round $kind);
        }
    };
    (@round ieee) => {
        /// Round each field once and retain the individual status flags.
        ///
        /// # Errors
        ///
        /// Rejects mismatched lengths. The first [crate::ParseError] is
        /// reported as [ConversionError::Invalid] at its row index.
        pub fn batch_parse_round(
            fields: &[&str], out: &mut [(Self, Status)], mode: Rounding,
        ) -> Result<(), BatchError> {
            rows!(out; fields => s; match Self::parse_round(s, mode) {
                Ok(pair) => Ok(pair),
                Err(_) => Err(ConversionError::Invalid),
            })
        }

        /// [Self::batch_parse_round] in a constant expression.
        ///
        /// # Errors
        ///
        /// Rejects mismatched lengths and the first invalid row.
        pub const fn const_batch_parse_round(
            fields: &[&str], out: &mut [(Self, Status)], mode: Rounding,
        ) -> Result<(), BatchError> {
            rows!(out; fields => s; match Self::const_parse_round(s, mode) {
                Ok(pair) => Ok(pair),
                Err(_) => Err(ConversionError::Invalid),
            })
        }
    };
    (@round $kind:ident) => {
        /// Round each field directly to this representation.
        ///
        /// # Errors
        ///
        /// Rejects a length mismatch or the first error from [Self::parse_round].
        pub fn batch_parse_round(
            fields: &[&str], out: &mut [Self], mode: Rounding,
        ) -> Result<(), BatchError> {
            rows!(out; fields => s; Self::parse_round(s, mode))
        }

        /// [Self::batch_parse_round] in a constant expression.
        ///
        /// # Errors
        ///
        /// Rejects a length mismatch or the first error from [Self::parse_round].
        pub const fn const_batch_parse_round(
            fields: &[&str], out: &mut [Self], mode: Rounding,
        ) -> Result<(), BatchError> {
            rows!(out; fields => s; Self::const_parse_round(s, mode))
        }
    };
}
crate::traits::decompose::formats!(parsers);
