import Std
namespace Decimal.RationalContext

-- Remainders of a 512-bit operation paired with admissible denominators
-- can overflow the 512-bit input representation.
theorem weighted (a b : Nat) (ha : a < 2^512) (hb : b < 2^256) :
    a*b < 2^1024 := by
  exact Nat.lt_of_le_of_lt (Nat.mul_le_mul (Nat.le_of_lt ha) (Nat.le_of_lt hb))
    (by decide +kernel)

-- If the reduced numerator or denominator exceeds the budget, an
-- admissible replacement cannot be equal. The factors witness that
-- every alternative exact representation is a multiple of the reduced pair.
theorem changed (a b p q k n d : Nat) (hk : 1 ≤ k) (hn : p ≤ n) (hd : q ≤ d)
    (h : n < a ∨ d < b) : ¬(p = a*k ∧ q = b*k) := by
  have x := Nat.mul_le_mul_left a hk
  have y := Nat.mul_le_mul_left b hk
  rw [Nat.mul_one] at x y
  omega
end Decimal.RationalContext
