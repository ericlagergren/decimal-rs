import Std

namespace Decimal.ProductLimits

-- bound is the absolute value of the most negative coefficient.
def valid (bound tiny overflow : Nat) : Prop :=
  2 * (bound * bound) < 10^tiny ∧ bound < 10^overflow

theorem widths : valid (2^31) 19 10 ∧ valid (2^63) 39 19 ∧
    valid (2^95) 58 29 ∧ valid (2^127) 77 39 := by
  unfold valid
  decide +kernel

theorem tiny_product (a b bound tiny overflow s : Nat)
    (hw : valid bound tiny overflow) (ha : a ≤ bound) (hb : b ≤ bound)
    (hs : tiny ≤ s) :
    a*b / 10^s = 0 ∧ a*b % 10^s = a*b ∧ 2*(a*b) < 10^s := by
  have h := Nat.mul_le_mul ha hb
  have lt := Nat.lt_of_lt_of_le hw.1 (Nat.pow_le_pow_right (by decide) hs)
  have small : a*b < 10^s := by omega
  exact ⟨Nat.div_eq_of_lt small, Nat.mod_eq_of_lt small, by omega⟩

theorem overflow_product (m bound tiny overflow s : Nat)
    (hw : valid bound tiny overflow) (hm : 0 < m) (hs : overflow ≤ s) :
    bound < m * 10^s := by
  have h := Nat.lt_of_lt_of_le hw.2 (Nat.pow_le_pow_right (by decide) hs)
  have hm' := Nat.mul_le_mul_right (10^s) hm
  simp at hm'
  omega

theorem scale_zero (a b : Nat) :
    a*b / 10^0 = a*b ∧ a*b % 10^0 = 0 := by simp [Nat.mod_one]

end Decimal.ProductLimits
