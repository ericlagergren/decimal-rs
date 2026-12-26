//! Parse, calculate and format columns in caller-provided buffers.
//!
//! Start with the associated `batch_*` method on the input type, such as
//! [`Fixed64::batch_mul_to`](crate::Fixed64::batch_mul_to). The destination
//! slice determines the output scale. For formatting, [`format()`] writes
//! adjacent fields and records the byte offsets separating them.
//!
//! # Recover a partial result
//!
//! A [`BatchError::Length`] leaves the whole destination alone. On
//! [`BatchError::Row`], the index names the first failing row. The preceding
//! rows are ready to use and the failing row and everything after it keep
//! their previous values.
//!
//! ```
//! use numkit::{ConversionError, Fixed64, batch::BatchError};
//!
//! type Cents = Fixed64<2>;
//! let fields = ["1.20", "0.005", "3.00"];
//! let mut out = [Cents::from_raw(-1); 3];
//! let result = Cents::batch_parse_exact(&fields, &mut out);
//! assert_eq!(result, Err(BatchError::Row {
//!     index: 1,
//!     error: ConversionError::Inexact,
//! }));
//! assert_eq!(out.map(Cents::raw), [120, -1, -1]);
//! ```
//!
//! For BID and DPD arithmetic, a division by zero or other exceptional
//! result produces a value and [`Status`] for that row. Processing continues.
//! See [`FormatError`] for the separate capacity rules on text output.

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
        rows!(@from 0; $out; $($input => $x),+; $op);
        Ok(())
    }};
    // Number the rows from the start of the caller's slice.
    (@from $start:expr; $out:ident; $($input:ident => $x:ident),+; $op:expr) => {{
        let end = $start + $out.len();
        let mut dst = $out;
        $(let mut $input = $input;)+
        while let [slot, rest @ ..] = dst {
            $(
                let Some((&$x, tail)) = $input.split_first() else {
                    return Err(BatchError::Length);
                };
                $input = tail;
            )+
            let index = end - rest.len() - 1;
            match $op {
                Ok(value) => *slot = value,
                Err(error) => return Err(BatchError::Row { index, error }),
            }
            dst = rest;
        }
    }};
}

/// Try a kernel on blocks of decreasing size, where the row names stand for
/// the whole block. The kernel returns its results by value, so a rejected
/// block is still unchanged when the scalar rows start.
macro_rules! blocks {
    ($out:ident; $($input:ident => $x:ident),+; $block:expr; $op:expr) => {{
        let len = $out.len();
        if $($input.len() != len)||+ {
            return Err(BatchError::Length);
        }
        let mut dst = $out;
        $(let mut $input = $input;)+
        blocks!(@pass 64, len; dst; $($input => $x),+; $block; $op);
        blocks!(@pass 8, len; dst; $($input => $x),+; $block; $op);
        // Repeat the first row to fill the last block.
        let rest = dst.len();
        if let ($(Some(($x, _)),)+) = ($($input.split_first(),)+) {
            $(
                let mut fill = [*$x; 8];
                fill.split_at_mut(rest).0.copy_from_slice($input);
                let $x = &fill;
            )+
            if let Some(values) = $block {
                dst.copy_from_slice(values.split_at(rest).0);
            } else {
                let start = len - rest;
                rows!(@from start; dst; $($input => $x),+; $op);
            }
        }
        Ok(())
    }};
    (@pass $size:literal, $len:ident; $dst:ident; $($input:ident => $x:ident),+; $block:expr; $op:expr) => {
        while $dst.len() >= $size {
            let start = $len - $dst.len();
            let Some((block, rest)) = $dst.split_first_chunk_mut::<$size>() else {
                return Err(BatchError::Length);
            };
            $(
                let Some(($x, tail)) = $input.split_first_chunk::<$size>() else {
                    return Err(BatchError::Length);
                };
                $input = tail;
            )+
            if let Some(values) = $block {
                *block = values;
            } else {
                let block = block.as_mut_slice();
                $(let $input = $x.as_slice();)+
                rows!(@from start; block; $($input => $x),+; $op);
            }
            $dst = rest;
        }
    };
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
                arithmetic!(@sum $t, add_block, checked_add, out, a, b)
            }

            /// Subtract corresponding rows.
            ///
            /// # Errors
            ///
            /// Rejects mismatched lengths or the first overflowing row.
            pub const fn batch_sub(a: &[Self], b: &[Self], out: &mut [Self]) -> Result<(), BatchError> {
                arithmetic!(@sum $t, sub_block, checked_sub, out, a, b)
            }

            arithmetic!(@kernels $kind, $t);
        }
    };
    (@sum Fixed32, $block:ident, $kernel:ident, $out:ident, $a:ident, $b:ident) => {
        blocks!($out; $a => x, $b => y; Self::$block(x, y); x.$kernel(y))
    };
    (@sum Fixed64, $block:ident, $kernel:ident, $out:ident, $a:ident, $b:ident) => {
        blocks!($out; $a => x, $b => y; Self::$block(x, y); x.$kernel(y))
    };
    (@sum $t:ident, $block:ident, $kernel:ident, $out:ident, $a:ident, $b:ident) => {
        rows!($out; $a => x, $b => y; x.$kernel(y))
    };
    (@product $t:ident) => {
        /// Multiply corresponding rows.
        ///
        /// # Errors
        ///
        /// Returns a length mismatch or the first scalar error. See [crate::batch].
        pub const fn batch_mul(a: &[Self], b: &[Self], out: &mut [Self], mode: Rounding) -> Result<(), BatchError> {
            blocks!(out; a => x, b => y; Self::mul_block(x, y, mode); x.checked_mul(y, mode))
        }
        arithmetic!(@quotient checked_div);
    };
    (@kernels fixed, Fixed32) => { arithmetic!(@product Fixed32); };
    (@kernels fixed, Fixed64) => { arithmetic!(@product Fixed64); };
    (@kernels fixed, Fixed128) => { arithmetic!(@product Fixed128); };
    (@kernels dotnet, $t:ident) => {
        arithmetic!(@rounded checked_mul_round, checked_div_round);
    };
    (@kernels scaled, Scaled256) => {
        fixed_ops!(batch_mul, checked_mul, "Multiply corresponding rows.", const; b => y);
        arithmetic!(@quotient checked_div);
    };
    (@kernels scaled, $t:ident) => {
        arithmetic!(@rounded checked_mul, checked_div);
    };
    (@kernels fixed, $t:ident) => {
        arithmetic!(@rounded checked_mul, checked_div);
    };
    (@rounded $mul:ident, $div:ident) => {
        fixed_ops!(batch_mul, $mul, "Multiply corresponding rows.", const; b => y);
        arithmetic!(@quotient $div);
    };
    (@quotient $div:ident) => {
        fixed_ops!(batch_div, $div, "Divide corresponding rows.", const; b => y);
        fixed_ops!(batch_mul_add, checked_mul_add, "Fuse a × b + c with one rounding per row.", const; b => y, c => z);
        fixed_ops!(const_batch_mul, const_mul, "Multiply in constant expressions.", const; b => y);
        fixed_ops!(const_batch_div, const_div, "Divide in constant expressions.", const; b => y);
        fixed_ops!(const_batch_mul_add, const_mul_add, "Fuse a × b + c in constant expressions.", const; b => y, c => z);
    };
}
crate::traits::decompose::formats!(arithmetic);

/// Compile-time scales can differ on both inputs and on the output.
macro_rules! mixed {
    (@rescale Fixed32, $out:ident, $a:ident, $mode:ident) => {
        blocks!($out; $a => x; Self::rescale_block(x, $mode); x.checked_rescale($mode))
    };
    (@product Fixed32, $out:ident, $a:ident, $b:ident, $mode:ident) => {
        blocks!($out; $a => x, $b => y; Self::mul_block(x, y, $mode); x.checked_mul_to(y, $mode))
    };
    (@rescale Fixed64, $out:ident, $a:ident, $mode:ident) => {
        blocks!($out; $a => x; Self::rescale_block(x, $mode); x.checked_rescale($mode))
    };
    (@product Fixed64, $out:ident, $a:ident, $b:ident, $mode:ident) => {
        blocks!($out; $a => x, $b => y; Self::mul_block(x, y, $mode); x.checked_mul_to(y, $mode))
    };
    (@rescale Fixed128, $out:ident, $a:ident, $mode:ident) => {
        blocks!($out; $a => x; Self::rescale_block(x, $mode); x.checked_rescale($mode))
    };
    (@product Fixed128, $out:ident, $a:ident, $b:ident, $mode:ident) => {
        blocks!($out; $a => x, $b => y; Self::mul_block(x, y, $mode); x.checked_mul_to(y, $mode))
    };
    (@rescale $t:ident, $out:ident, $a:ident, $mode:ident) => {
        rows!($out; $a => x; x.checked_rescale($mode))
    };
    (@product $t:ident, $out:ident, $a:ident, $b:ident, $mode:ident) => {
        rows!($out; $a => x, $b => y; x.checked_mul_to(y, $mode))
    };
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
                mixed!(@rescale $t, out, a, mode)
            }

            /// Multiply directly to the output scale.
            ///
            /// # Errors
            ///
            /// Returns a length mismatch or the first scalar error. See [crate::batch].
            pub const fn batch_mul_to<const B:i16, const OUT:i16>(
                a: &[Self], b: &[crate::$t<$($p,)? B>], out: &mut [crate::$t<$($p,)? OUT>], mode: Rounding,
            ) -> Result<(), BatchError> {
                mixed!(@product $t, out, a, b, mode)
            }

            mixed!(@op $t $(<$p>)?, batch_div_to, checked_div_to, "Divide directly to the output scale.");
            mixed!(@op $t $(<$p>)?, const_batch_mul_to, const_mul_to, "Multiply to scale in constant expressions.");
            mixed!(@op $t $(<$p>)?, const_batch_div_to, const_div_to, "Divide to scale in constant expressions.");
        }
    };
    (@op $t:ident $(<$p:ident>)?, $name:ident, $kernel:ident, $doc:literal) => {
        #[doc = $doc]
        ///
        /// # Errors
        ///
        /// Returns a length mismatch or the first scalar error. See [crate::batch].
        pub const fn $name<const B:i16, const OUT:i16>(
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

mod blocks;
mod parse;
mod text;
pub use text::{FormatError, format};
