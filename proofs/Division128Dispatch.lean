import Std

namespace Decimal.Division128Dispatch

-- Common contract for the portable limb divider and reciprocal divider
-- at the same decimal shift. The scaled numerator is a * 10^k.
theorem unique (n d q r p s : Nat) (x : n = q*d + r) (y : n = p*d + s)
    (hr : r < d) (hs : s < d) : q = p ∧ r = s := by
  have eq : q = p := by
    apply Nat.le_antisymm
    · apply Nat.le_of_not_lt
      intro h
      have bound := Nat.mul_le_mul_right d (show p+1 ≤ q by omega)
      rw [Nat.succ_mul] at bound
      omega
    · apply Nat.le_of_not_lt
      intro h
      have bound := Nat.mul_le_mul_right d (show q+1 ≤ p by omega)
      rw [Nat.succ_mul] at bound
      omega
  subst p
  exact ⟨rfl, by omega⟩

-- Power table indices and shift limits in scaled_division for nonzero
-- decimal128 coefficients. The optional extra digit only affects k.
theorem indices (a b : Nat) (ha : 1 ≤ a ∧ a ≤ 34) (hb : 1 ≤ b ∧ b ≤ 34) :
    34-a < 39 ∧ 34-b < 39 ∧
    (b ≤ 4 → 33+b-a < 39 ∧ 33+b-a+1 ≤ 67) ∧
    (33+b ≥ a ∧ 34+b-a ≤ 67) := by
  omega

end Decimal.Division128Dispatch
