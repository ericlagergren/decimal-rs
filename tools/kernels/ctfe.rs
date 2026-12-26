//! Force rustc to evaluate a decimal128 tail during metadata generation.
use numkit::Bid128;
// The literal works before and after the split into runtime and const parsers.
pub const X: Bid128 = numkit::dec!(32.25 as Bid128);
pub const VALUE: Bid128 = match X.const_try_erfc() {
    Ok(x) => x,
    Err(_) => unreachable!(),
};
