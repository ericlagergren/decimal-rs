import Std

namespace Decimal.SharedTransform

-- The all-maximum diagonal is the limiting case for each radix.
-- The Z3 suites extract the same primes and limit from the Rust source
-- and separately check the modular lifts and radix carry identities.
theorem capacity :
    let p : Nat := 4611685606110527489
    let q : Nat := 4611685692009873409
    let r : Nat := 4611685941117976577
    2^26 * (2^64 - 1)^2 < p*q*r ∧ 2^26 * (10^19 - 1)^2 < p*q*r ∧
    4*r < 2^64 ∧ 2^64 < 5*p ∧ 10^19 < 3*p := by
  decide

-- Descending table construction reads the even powers from the
-- next stage. They never overlap the entries currently being written.
theorem roots (h i n : Nat) (stage : 4*h ≤ n) (index : i < h) :
    h+i < 2*h ∧ 2*h ≤ 2*h+2*i ∧ 2*h+2*i < n := by
  omega

-- A forward or backward butterfly consumes one twiddle and exactly
-- one word from each half of the current row.
theorem butterfly (n j h i : Nat) (row : j+2*h ≤ n) (index : i < h) :
    h+i < n ∧ j+i < j+h ∧ j+h+i < n := by
  omega

-- A repaired coefficient has exactly one wrapped partner. The suffix
-- read starts at h, with the last requested coefficient below t.
theorem repair (n h i t : Nat) (short : 2*h ≤ t) (fits : 2*t ≤ n)
    (index : i < h) : h+i < t ∧ n+i < n+h ∧ n+h ≤ 2*n ∧ i < n := by
  omega

end Decimal.SharedTransform
