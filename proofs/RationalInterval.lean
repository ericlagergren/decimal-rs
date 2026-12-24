import Std

namespace Decimal.RationalInterval

-- x+r/b maps to b/r, reversing order.
theorem reflect (r s b d : Nat) (h : r*d ≤ s*b) : d*r ≤ b*s := by
  rw [Nat.mul_comm d, Nat.mul_comm b]
  exact h

-- The reconstructed denominator is q*t+v*u for the tail t/u.
-- When the tail interval admits the integer k, fractions t/u in it
-- have t ≥ k (the original lower endpoint exceeds k-1) and u ≥ 1.
theorem minimum (q v k t u : Nat) (hu : 1 ≤ u)
    (hk : (k-1)*u < t) : q*k+v ≤ q*t+v*u := by
  have h := Nat.mul_le_mul_left (k-1) hu
  rw [Nat.mul_one] at h
  have m := Nat.mul_le_mul_left v hu
  rw [Nat.mul_one] at m
  exact Nat.add_le_add (Nat.mul_le_mul_left q (by omega)) m

-- Prefixing a common term transforms coefficients of the objective.
theorem step (q v x t u : Nat) :
    q*(x*t+u)+v*t = (x*q+v)*t+q*u := by
  rw [Nat.mul_add, Nat.add_mul, Nat.mul_comm x q, Nat.mul_assoc q x]
  omega

end Decimal.RationalInterval
