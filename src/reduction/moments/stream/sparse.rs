//! Single-column reductions sharing the sparse moment representation.
use core::marker::PhantomData;

use super::{Bins, Column, term};
use crate::{
    Bid256, ConversionError, Dpd256, Rounding, Status,
    bounded::{Value, product_256},
};

/// A sparse signed sum with quantum and zero-sign history.
#[derive(Clone, Debug)]
struct Sum<const N: usize> {
    /// One signed total per occupied radix position.
    column: Column<N>,
    /// Number of accepted terms, including zeros.
    count: u64,
    /// Minimum exponent, zero for the empty state.
    quantum: i64,
    /// One bit per observed sign.
    signs: u8,
}

impl<const N: usize> Sum<N> {
    /// Empty states round to positive zero.
    const EMPTY: Self = Self {
        column: Column::EMPTY,
        count: 0,
        quantum: 0,
        signs: 0,
    };

    /// Check both failure modes before modifying any field.
    const fn merge<const M: usize>(&mut self, rhs: &Sum<M>) -> Result<(), ConversionError> {
        let Some(count) = self.count.checked_add(rhs.count) else {
            return Err(ConversionError::Range);
        };
        if !self.column.fits(&rhs.column) {
            return Err(ConversionError::Range);
        }
        if rhs.count != 0 && (self.count == 0 || rhs.quantum < self.quantum) {
            self.quantum = rhs.quantum;
        }
        self.column.combine(&rhs.column);
        self.signs |= rhs.signs;
        self.count = count;
        Ok(())
    }

    /// A single aligned product occupies at most ten positions.
    const fn push(&mut self, v: Value) -> Result<(), ConversionError> {
        self.merge(&Sum::<10> {
            column: Column::single(v),
            count: 1,
            quantum: v.e,
            signs: if v.neg { 2 } else { 1 },
        })
    }

    /// Replay the occupied positions only. Normalization handles borrow
    /// through arbitrary gaps and keeps a sticky bit through division.
    #[expect(
        clippy::indexing_slicing,
        reason = "used is bounded by column capacity"
    )]
    const fn finish(&self, d: u64, mode: Rounding) -> Value {
        let mut out = Bins::new(self.quantum);
        loop {
            let mut i = 0;
            while i < self.column.used {
                term(
                    &mut out,
                    self.column.digits[i],
                    1,
                    18 * self.column.positions[i],
                    false,
                );
                i += 1;
            }
            if !out.advance() {
                break;
            }
        }
        let (head, neg) = out.finish(self.signs, mode);
        head.divide(d).value(neg, self.quantum)
    }
}

/// Identical lifecycle with separate sum and dot type identities.
macro_rules! accumulator {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone,Debug)]
        pub struct $name<T,const N:usize=32>(Sum<N>,PhantomData<T>);
        impl<T,const N:usize> Default for $name<T,N>{
            fn default()->Self{Self::new()}
        }
        impl<T,const N:usize> $name<T,N>{
            /// Empty state with N distinct base-10^18 positions. Positions
            /// remain occupied after cancellation until cleared.
            pub const fn new()->Self{Self(Sum::EMPTY,PhantomData)}
            /// Reset the count, sign history and occupied positions.
            pub const fn clear(&mut self){self.0=Sum::EMPTY;}
            /// Accepted term count.
            pub const fn len(&self)->u64{self.0.count}
            /// Whether there are no observations.
            pub const fn is_empty(&self)->bool{self.len()==0}
            /// Merge a partial reduction without rounding it.
            ///
            /// # Errors
            ///
            /// Capacity or count overflow returns [ConversionError::Range] without mutation.
            pub const fn merge<const M:usize>(&mut self,rhs:&$name<T,M>)->Result<(),ConversionError>{
                self.0.merge(&rhs.0)
            }
        }
    }
}
accumulator!(
    /// Exact allocation-free sum for [Bid256] and [Dpd256] with bounded sparse storage.
    /// For guaranteed full capacity use [crate::BorrowedSum].
    SparseSum
);
accumulator!(
    /// Exact allocation-free dot product for [Bid256] and [Dpd256] with bounded sparse storage.
    /// For guaranteed full capacity use [crate::BorrowedDot].
    SparseDot
);

/// Bind the two interchange encodings to the same signed column.
macro_rules! methods {
    ($t:ident) => {
        impl<const N: usize> SparseSum<$t, N> {
            /// Add a finite term exactly.
            ///
            /// # Errors
            ///
            /// Nonfinite input, count overflow or insufficient positions leave the state unchanged.
            pub const fn push(&mut self, x: $t) -> Result<(), ConversionError> {
                let Some(v) = x.finite_value() else {
                    return Err(ConversionError::NonFinite);
                };
                self.0.push(v)
            }
            /// Round once without consuming the state.
            pub const fn finish_round(&self, mode: Rounding) -> ($t, Status) {
                $t::reduction_round(self.0.finish(1, mode), mode)
            }
            /// Divide by the count before rounding.
            ///
            /// # Errors
            ///
            /// An empty accumulator has no mean.
            pub const fn mean_round(
                &self,
                mode: Rounding,
            ) -> Result<($t, Status), ConversionError> {
                if self.is_empty() {
                    return Err(ConversionError::Invalid);
                }
                $t::finish_reduction(self.0.finish(self.len(), mode), mode)
            }
        }
        impl<const N: usize> SparseDot<$t, N> {
            /// Add a product without intermediate rounding.
            ///
            /// # Errors
            ///
            /// Nonfinite input, count overflow or insufficient positions leave the state unchanged.
            pub const fn add_product(&mut self, x: $t, y: $t) -> Result<(), ConversionError> {
                let (Some(a), Some(b)) = (x.finite_value(), y.finite_value()) else {
                    return Err(ConversionError::NonFinite);
                };
                self.0
                    .push(Value::new(a.neg ^ b.neg, product_256(a.m, b.m), a.e + b.e))
            }
            /// Round once without consuming the state.
            pub const fn finish_round(&self, mode: Rounding) -> ($t, Status) {
                $t::reduction_round(self.0.finish(1, mode), mode)
            }
        }
    };
}
methods!(Bid256);
methods!(Dpd256);
