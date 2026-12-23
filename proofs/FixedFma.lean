import Std

namespace Decimal.FixedFma

-- Expanding the product and the addend to their common finer scale
-- preserves the signed numerator, even across complete cancellation.
theorem numerator (a b c : Int) (s : Nat) :
    (a * b + c * 10^s) * 10^s = a * b * 10^s + c * 10^(s+s) := by
  rw [Int.add_mul, Int.pow_add, Int.mul_assoc c]

-- The exact four-word product is a valid input to the wide rounding
-- kernel. For a nonzero scale the addend is combined after the cut.
theorem capacity (a b c : Nat) (ha : a ≤ 2^255) (hb : b ≤ 2^255)
    (hc : c ≤ 2^255) : a*b + c < 2^512 := by
  have := Nat.mul_le_mul ha hb
  omega

-- Multiplying MAX by two can overflow before the addend cancels it.
theorem cancellation (m : Int) (h : 0 < m) :
    m < m * 2 ∧ m * 2 + (-m - 1) = m - 1 := by
  omega

end Decimal.FixedFma
