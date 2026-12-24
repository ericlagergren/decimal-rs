//! Checked operations on parallel slices, with caller-owned results.
//!
//! All lengths must agree. On a scalar error, only rows strictly before the
//! reported index have been written. IEEE arithmetic writes a value and
//! status per row, even for exceptional results, and continues.
//!
//! Use the associated methods on the input type. The output slice selects
//! the destination scale. Runtime and const variants call their respective
//! scalar kernels. Methods without a separate const variant are themselves
//! constant-evaluable.
//!
//! ```
//! use decimal::{Fixed64, Rounding};
//! let prices = [Fixed64::<3>::from_raw(1255), Fixed64::from_raw(2500)];
//! let units = [Fixed64::<0>::from_raw(3), Fixed64::from_raw(2)];
//! let mut cents = [Fixed64::<2>::ZERO; 2];
//! Fixed64::batch_mul_to(&prices, &units, &mut cents, Rounding::HalfEven)?;
//! assert_eq!(cents.map(Fixed64::raw), [376, 500]);
//! # Ok::<(), decimal::batch::BatchError>(())
//! ```

use core::fmt;

use crate::{ConversionError, Rounding, Status};

/// A shape error leaves the destination unchanged. A row error commits the
/// successful prefix and preserves the rest of the destination.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BatchError {
    /// Input and output lengths differ.
    Length,
    /// The first failing scalar operation.
    Row {
        /// Zero-based row index.
        index: usize,
        /// Error from the scalar operation.
        error: ConversionError,
    },
}

impl fmt::Display for BatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Length => f.write_str("decimal batch length mismatch"),
            Self::Row { index, error } => write!(f, "decimal row {index}: {error}"),
        }
    }
}

impl core::error::Error for BatchError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Length => None,
            Self::Row { error, .. } => Some(error),
        }
    }
}

/// A single traversal for unary, binary and ternary kernels. Slice patterns
/// let the const and runtime paths share the same bounds and commit point.
macro_rules! rows {
    ($out:ident; $($input:ident => $x:ident),+; $op:expr) => {{
        let len = $out.len();
        if $($input.len() != len)||+ {
            return Err(BatchError::Length);
        }
        let mut dst = $out;
        $(let mut $input = $input;)+
        while let [slot, rest @ ..] = dst {
            $(
                let Some((&$x, tail)) = $input.split_first() else {
                    return Err(BatchError::Length);
                };
                $input = tail;
            )+
            let index = len - rest.len() - 1;
            match $op {
                Ok(value) => *slot = value,
                Err(error) => return Err(BatchError::Row { index, error }),
            }
            dst = rest;
        }
        Ok(())
    }};
}

/// Fixed-point results have no exceptional encodings.
macro_rules! fixed_ops {
    ($name:ident, $kernel:ident, $doc:literal $(, $qual:ident)?; $($arg:ident => $row:ident),+) => {
        #[doc = $doc]
        ///
        /// # Errors
        ///
        /// Returns a length mismatch or the first scalar error. See [crate::batch].
        pub $($qual)? fn $name(a: &[Self], $($arg: &[Self],)+ out: &mut [Self], mode: Rounding)
            -> Result<(), BatchError>
        {
            rows!(out; a => x, $($arg => $row),+; x.$kernel($($row,)+ mode))
        }
    };
}

/// Interchange results include all status flags, including inexact rounding.
macro_rules! ieee_op {
    ($name:ident, $kernel:ident, $doc:literal $(, $qual:ident)?; $($arg:ident => $row:ident),+) => {
        #[doc = $doc]
        ///
        /// # Errors
        ///
        /// Rejects mismatched lengths before writing any results.
        pub $($qual)? fn $name(a: &[Self], $($arg: &[Self],)+ out: &mut [(Self, Status)], mode: Rounding)
            -> Result<(), BatchError>
        {
            rows!(out; a => x, $($arg => $row),+; Ok(x.$kernel($($row,)+ mode)))
        }
    };
}

/// Keep the runtime multiply and divide fast paths for fixed scales.
macro_rules! arithmetic {
    ($t:ident, ieee) => {
        impl crate::$t {
            ieee_op!(batch_add_round, add_round, "Add with per-row flags."; b => y);
            ieee_op!(batch_sub_round, sub_round, "Subtract with per-row flags."; b => y);
            ieee_op!(batch_mul_round, mul_round, "Multiply with per-row flags."; b => y);
            ieee_op!(batch_div_round, div_round, "Divide with per-row flags."; b => y);
            ieee_op!(batch_mul_add_round, mul_add_round, "Fuse a × b + c with per-row flags."; b => y, c => z);
            ieee_op!(const_batch_add_round, const_add_round, "Add in constant expressions.", const; b => y);
            ieee_op!(const_batch_sub_round, const_sub_round, "Subtract in constant expressions.", const; b => y);
            ieee_op!(const_batch_mul_round, const_mul_round, "Multiply in constant expressions.", const; b => y);
            ieee_op!(const_batch_div_round, const_div_round, "Divide in constant expressions.", const; b => y);
            ieee_op!(const_batch_mul_add_round, const_mul_add_round, "Fuse a × b + c in constant expressions.", const; b => y, c => z);
        }
    };
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? crate::$t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Add corresponding rows.
            ///
            /// # Errors
            ///
            /// Rejects mismatched lengths or the first overflowing row.
            pub const fn batch_add(a: &[Self], b: &[Self], out: &mut [Self]) -> Result<(), BatchError> {
                rows!(out; a => x, b => y; x.checked_add(y))
            }

            /// Subtract corresponding rows.
            ///
            /// # Errors
            ///
            /// Rejects mismatched lengths or the first overflowing row.
            pub const fn batch_sub(a: &[Self], b: &[Self], out: &mut [Self]) -> Result<(), BatchError> {
                rows!(out; a => x, b => y; x.checked_sub(y))
            }

            arithmetic!(@kernels $kind, $t);
        }
    };
    (@kernels dotnet, $t:ident) => {
        arithmetic!(@rounded checked_mul_round, checked_div_round, const);
    };
    (@kernels scaled, Scaled256) => {
        arithmetic!(@rounded checked_mul, checked_div);
    };
    (@kernels scaled, $t:ident) => {
        arithmetic!(@rounded checked_mul, checked_div, const);
    };
    (@kernels fixed, $t:ident) => {
        arithmetic!(@rounded checked_mul, checked_div);
    };
    (@rounded $mul:ident, $div:ident $(, $qual:ident)?) => {
        fixed_ops!(batch_mul, $mul, "Multiply corresponding rows." $(, $qual)?; b => y);
        fixed_ops!(batch_div, $div, "Divide corresponding rows." $(, $qual)?; b => y);
        fixed_ops!(batch_mul_add, checked_mul_add, "Fuse a × b + c with one rounding per row." $(, $qual)?; b => y, c => z);
        fixed_ops!(const_batch_mul, const_mul, "Multiply in constant expressions.", const; b => y);
        fixed_ops!(const_batch_div, const_div, "Divide in constant expressions.", const; b => y);
        fixed_ops!(const_batch_mul_add, const_mul_add, "Fuse a × b + c in constant expressions.", const; b => y, c => z);
    };
}
crate::decompose::formats!(arithmetic);

/// Compile-time scales can differ on both inputs and on the output.
macro_rules! mixed {
    ($t:ident $(<$p:ident>)?) => {
        impl<$(const $p:i16,)? const S:i16> crate::$t<$($p,)? S>
        $(where (): crate::NumericPrecision<$p>)? {
            /// Rescale each row with one rounding at the output scale.
            ///
            /// # Errors
            ///
            /// Rejects mismatched lengths or the first overflowing row.
            pub const fn batch_rescale<const OUT:i16>(
                a: &[Self], out: &mut [crate::$t<$($p,)? OUT>], mode: Rounding,
            ) -> Result<(), BatchError> {
                rows!(out; a => x; x.checked_rescale(mode))
            }

            mixed!(@op $t $(<$p>)?, batch_mul_to, checked_mul_to, "Multiply directly to the output scale.");
            mixed!(@op $t $(<$p>)?, batch_div_to, checked_div_to, "Divide directly to the output scale.");
            mixed!(@op $t $(<$p>)?, const_batch_mul_to, const_mul_to, "Multiply to scale in constant expressions.", const);
            mixed!(@op $t $(<$p>)?, const_batch_div_to, const_div_to, "Divide to scale in constant expressions.", const);
        }
    };
    (@op $t:ident $(<$p:ident>)?, $name:ident, $kernel:ident, $doc:literal $(, $qual:ident)?) => {
        #[doc = $doc]
        ///
        /// # Errors
        ///
        /// Returns a length mismatch or the first scalar error. See [crate::batch].
        pub $($qual)? fn $name<const B:i16, const OUT:i16>(
            a: &[Self], b: &[crate::$t<$($p,)? B>], out: &mut [crate::$t<$($p,)? OUT>], mode: Rounding,
        ) -> Result<(), BatchError> {
            rows!(out; a => x, b => y; x.$kernel(y, mode))
        }
    };
}
mixed!(Fixed32);
mixed!(Fixed64);
mixed!(Fixed96);
mixed!(Fixed128);
mixed!(Fixed256);
mixed!(Numeric<P>);

mod parse;
mod text;
pub use text::{FormatError, format};
