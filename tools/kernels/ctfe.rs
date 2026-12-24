//! Force rustc to evaluate a decimal128 tail during metadata generation.
use decimal::Bid128;
pub const X: Bid128 = match Bid128::parse_quantum("32.25") {
    Ok(x) => x,
    Err(_) => unreachable!(),
};
pub const VALUE: Bid128 = match X.const_try_erfc() {
    Ok(x) => x,
    Err(_) => unreachable!(),
};
