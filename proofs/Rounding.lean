import Std

/- Mathematical lemmas for decimal rounding. This file models exact naturals.
   It does not assume a particular limb size or extract a program from Rust. -/
namespace Decimal
-- q is the lower endpoint, r the residual numerator, d the denominator.
def nearest (q r d : Nat) : Nat :=
  if 2*r > d ∨ (2*r = d ∧ q%2 = 1) then q+1 else q

theorem nearest_contract (q r d : Nat) (hr : r < d) :
    let z := nearest q r d
    (z = q ∧ 2*r ≤ d ∨ z = q+1 ∧ 2*(d-r) ≤ d) ∧
    (2*r = d → z%2 = 0) := by
  unfold nearest
  split <;> omega

-- k is a positive half-divisor, so the radix divisor is 2*k.
-- When an additional discarded tail t/d is in [0,1), only the
-- exact-midpoint case needs to inspect whether this tail is nonzero.
theorem sticky (q r k t d : Nat) (ht : t < d) :
    nearest q (r*d+t) (2*(k*d)) =
      if r > k ∨ (r = k ∧ (t ≠ 0 ∨ q%2 = 1)) then q+1 else q := by
  unfold nearest
  by_cases h : r < k
  · have le := Nat.mul_le_mul_right d h
    change (r+1)*d ≤ k*d at le
    rw [Nat.add_mul, Nat.one_mul] at le
    split <;> split <;> omega
  by_cases h' : r = k
  · subst r
    split <;> split <;> omega
  · have le := Nat.mul_le_mul_right d (show k+1 ≤ r by omega)
    rw [Nat.add_mul, Nat.one_mul] at le
    split <;> split <;> omega

-- An interval for a transcendental value proves a result when both
-- endpoints round identically. Assumes a common quantum and denominator.
theorem monotone_residual (q a b d : Nat) (h : a ≤ b) :
    nearest q a d ≤ nearest q b d := by
  unfold nearest
  split <;> split <;> omega

theorem enclosure (q lo x hi d : Nat) (lower : lo ≤ x) (upper : x ≤ hi)
    (agree : nearest q lo d = nearest q hi d) :
    nearest q x d = nearest q lo d := by
  have left := monotone_residual q lo x d lower
  have right := monotone_residual q x hi d upper
  omega

end Decimal
