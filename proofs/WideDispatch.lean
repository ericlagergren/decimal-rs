import Std

namespace Decimal.WideDispatch

-- Equal bit lengths give common lower and upper powers of two.
-- The preceding comparison has already established d <= n.
theorem one (n d lo : Nat) (order : d ≤ n) (high : n < 2*lo)
    (low : lo ≤ d) : n = 1*d + (n-d) ∧ n-d < d := by
  omega

-- A single binary digit preserves the equation and halves the bound
-- on the residual. Here w is the divisor shifted to the next position.
theorem bitStep (r w : Nat) (bound : r < 2*w) :
    (r < w ∧ r = 0*w + r) ∨ (r ≥ w ∧ r-w < w ∧ r = 1*w + (r-w)) := by
  omega

-- A divisor occupying more than four words bounds the quotient
-- independently of which of the two kernels produced it.
theorem quotient (n d q r : Nat) (hn : n < 2^512) (hd : 2^256 ≤ d)
    (identity : n = q*d+r) : q < 2^256 := by
  have h := Nat.mul_le_mul_left q hd
  omega

-- The zero high half satisfies the limb divider's entry condition.
-- Remove the common normalization factor from its result.
theorem unshift (n d q r s : Nat) (positive : 0 < s)
    (identity : s*n = s*(q*d) + s*r) (small : s*r < s*d) :
    0 < d ∧ n = q*d+r ∧ r < d := by
  have lt : r < d := Nat.lt_of_mul_lt_mul_left small
  rw [← Nat.mul_add] at identity
  exact ⟨by omega, Nat.eq_of_mul_eq_mul_left positive identity, lt⟩

end Decimal.WideDispatch
