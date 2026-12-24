import Std

namespace Decimal.LimbBoundary

-- At biased exponent e the coefficient is measured in units of Etiny.
-- The threshold is the smallest normal number in those units.
theorem exactTiny (m e p : Nat) (he : e < p - 1) :
    m * 10^e < 10^(p-1) ↔ m < 10^(p-1-e) := by
  have h : 10^(p-1) = 10^(p-1-e) * 10^e := by
    rw [← Nat.pow_add, Nat.sub_add_cancel (Nat.le_of_lt he)]
  rw [h, Nat.mul_lt_mul_right (by exact Nat.pow_pos (by decide : 0 < 10))]

-- Once the precision cut has produced a full coefficient, only a
-- carry can overflow at TOP. Below TOP a single carry still fits.
theorem overflow (e top q limit : Nat) (hq : q < limit) (inc : Nat) (hi : inc ≤ 1) :
    top < e + (if q + inc = limit then 1 else 0) ↔
      top < e ∨ (e = top ∧ inc = 1 ∧ q = limit - 1) := by
  split <;> omega

end Decimal.LimbBoundary
