import Std

namespace Decimal.SquareColumns

-- Column k intersects the strict upper triangle in two slices of
-- equal length. The right slice runs in reverse order.
theorem slices (n k : Nat) (hk : k < 2*n-1) :
    let start := k+1-n
    let count := (k+1)/2-start
    start+count ≤ n ∧ k/2+1+count ≤ n ∧ k/2 < n ∧
    2*count + (if k%2 = 0 then 1 else 0) = min (k+1) (2*n-1-k) := by
  dsimp
  split <;> omega

theorem pairs (n k i j : Nat) :
    let start := k+1-n
    let count := (k+1)/2-start
    (i < j ∧ j < n ∧ i+j=k) ↔
    (start ≤ i ∧ i-start < count ∧ j=k/2+1+(count-1-(i-start))) := by
  dsimp
  omega

-- The old column has at most one more term than this one. Thus
-- the inductive bound also covers the shrinking half. The last
-- column has one term and its output carry is a single digit.
theorem carry (terms prev incoming sum outgoing digit : Nat)
    (width : prev ≤ terms+1)
    (bound : incoming ≤ prev*9999999999999999999)
    (products : sum ≤ terms*9999999999999999999*9999999999999999999)
    (normalize : sum+incoming = outgoing*10000000000000000000+digit) :
    outgoing ≤ terms*9999999999999999999 := by
  omega

-- Recombine the high bit of low with the doubled wrap count. Even
-- at 2^60 limbs the diagonal and carry fit before the final addition.
theorem doubling (wraps low center incoming bit rest c out : Nat)
    (size : wraps ≤ 1152921504606846976)
    (digit : center ≤ 9999999999999999999*9999999999999999999)
    (carryBound : incoming ≤ 1152921504606846976*9999999999999999999)
    (top : bit ≤ 1)
    (shift : 2*low = bit*340282366920938463463374607431768211456+rest)
    (overflow : c ≤ 1)
    (add : rest+center+incoming = c*340282366920938463463374607431768211456+out) :
    center+incoming < 340282366920938463463374607431768211456 ∧
    2*wraps+bit+c < 18446744073709551616 ∧
    2*(wraps*340282366920938463463374607431768211456+low)+center+incoming =
      (2*wraps+bit+c)*340282366920938463463374607431768211456+out := by
  omega

end Decimal.SquareColumns
