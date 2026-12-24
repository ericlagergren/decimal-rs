//! Full-range decimal256 reductions using exclusively borrowed storage.
use core::marker::PhantomData;

use super::{Bins, State};
use crate::{Bid256, ConversionError, Dpd256, Rounding, Status};

impl Bins for &mut [i64] {}

/// Full-range storage shared by the two interchange encodings.
macro_rules! borrowed {
    ($(#[$doc:meta])* $name:ident, $n:literal) => {
        $(#[$doc])*
        #[derive(Debug)]
        pub struct $name<'a,T> {
            /// Borrow the first WORDS entries exclusively.
            state: State<&'a mut [i64]>,
            /// Keep the encoding fixed across updates and merges.
            format: PhantomData<T>,
        }

        impl<'a,T> $name<'a,T> {
            /// Number of i64 words needed for all exponents and a u64 count.
            pub const WORDS:usize=$n;

            /// Clear the required prefix in place. Any excess storage is untouched.
            ///
            /// # Errors
            ///
            /// A short buffer returns [ConversionError::Range] before any write.
            pub fn new(storage:&'a mut [i64])->Result<Self,ConversionError> {
                let bins=storage.get_mut(..Self::WORDS).ok_or(ConversionError::Range)?;
                bins.fill(0);
                Ok(Self{state:State{bins,len:0,quantum:0,signs:0},format:PhantomData})
            }

            /// Reuse the borrowed storage for an independent reduction.
            pub fn clear(&mut self) {
                self.state.bins.fill(0);
                self.state.len=0;
                self.state.quantum=0;
                self.state.signs=0;
            }

            /// Count of accepted observations, including signed zeros.
            pub const fn len(&self)->u64 {self.state.len}

            /// Whether the count is zero.
            pub const fn is_empty(&self)->bool {self.len()==0}

            /// Combine two disjoint buffers, retaining the source.
            ///
            /// # Errors
            ///
            /// Count overflow leaves both states intact.
            pub fn merge(&mut self, other:&$name<'_,T>)->Result<(),ConversionError>{
                self.state.merge(&other.state)
            }
        }
    }
}

borrowed!(
    /// An exact decimal256 sum over caller-supplied bins. Use [Bid256] or [Dpd256].
    /// Put the buffer in static storage on targets with small stacks.
    BorrowedSum,174768
);
borrowed!(
    /// An exact decimal256 dot product over caller-supplied bins.
    /// Both [Bid256] and [Dpd256] use the same capacity.
    ///
    /// ```
    /// use std::sync::Mutex;
    ///
    /// use decimal::{Bid256, BorrowedDot, Rounding};
    ///
    /// const WORDS: usize = BorrowedDot::<Bid256>::WORDS;
    /// static BINS: Mutex<[i64; WORDS]> = Mutex::new([0; WORDS]);
    ///
    /// let mut storage = BINS.lock().unwrap();
    /// let mut dot = BorrowedDot::<Bid256>::new(storage.as_mut())?;
    /// dot.add_product(Bid256::MAX, Bid256::MAX)?;
    /// dot.add_product(Bid256::ONE, Bid256::ONE)?;
    /// dot.add_product(Bid256::MIN, Bid256::MAX)?;
    /// assert_eq!(dot.finish_round(Rounding::HalfEven).0, Bid256::ONE);
    /// # Ok::<(), decimal::ConversionError>(())
    /// ```
    BorrowedDot,349535
);

/// Use the original dense accumulation and rounding kernels for both encodings.
macro_rules! methods {
    ($t:ident) => {
        impl BorrowedSum<'_, $t> {
            /// Add one finite term, preserving its quantum even for zero.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite terms and count overflow without mutation.
            pub fn push(&mut self, x: $t) -> Result<(), ConversionError> {
                let v = x.finite_value().ok_or(ConversionError::NonFinite)?;
                self.state.insert(v, $t::FORMAT.etiny())
            }
            /// Round the exact sum without consuming it.
            pub fn finish_round(&self, mode: Rounding) -> ($t, Status) {
                $t::reduction_round(self.state.finish($t::FORMAT.etiny(), mode), mode)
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
                let s = &self.state;
                let value = crate::reduction::stream_mean(
                    s.bins,
                    s.len,
                    $t::FORMAT.etiny(),
                    s.quantum,
                    s.signs,
                    mode,
                );
                $t::finish_reduction(value, mode)
            }
        }
        impl BorrowedDot<'_, $t> {
            /// Add one unrounded product.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite terms and count overflow without mutation.
            pub fn add_product(&mut self, x: $t, y: $t) -> Result<(), ConversionError> {
                if !x.is_finite() || !y.is_finite() {
                    return Err(ConversionError::NonFinite);
                }
                self.state
                    .insert(x.fields().product(y.fields()), 2 * $t::FORMAT.etiny())
            }
            /// Round the exact dot product without consuming it.
            pub fn finish_round(&self, mode: Rounding) -> ($t, Status) {
                $t::reduction_round(self.state.finish(2 * $t::FORMAT.etiny(), mode), mode)
            }
        }
    };
}
methods!(Bid256);
methods!(Dpd256);
