import Std

namespace Decimal.FixedFma

-- Expanding the product and the addend to their common finer scale
-- preserves the signed numerator, even across complete cancellation.
theorem numerator (a b c d : Int) :
    (a * b + c * d) * d = a * b * d + c * (d * d) := by
  rw [Int.add_mul, Int.mul_assoc c]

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

-- Bound the sum of absolute products on the i128 fast path for
-- precisions through 19 digits and nonnegative scales through 18.
theorem small (a b c d : Nat) (ha : a ≤ 10^19) (hb : b ≤ 10^19)
    (hc : c ≤ 10^19) (hd : d ≤ 10^18) :
    a*b + c*d < 2^127 := by
  have h := Nat.add_le_add (Nat.mul_le_mul ha hb) (Nat.mul_le_mul hc hd)
  exact Nat.lt_of_le_of_lt h (by decide)

-- The fast path's divisor fits one limb. On the narrow branch
-- quotient and remainder also fit one limb before widening.
theorem narrow (n s : Nat) (hn : n < 2^64) (hs : s ≤ 18) :
    10^s < 2^64 ∧ n / 10^s < 2^64 ∧ n % 10^s < 2^64 := by
  have h : 10^s < 2^64 := Nat.lt_of_le_of_lt (Nat.pow_le_pow_right (by decide) hs) (by decide)
  exact ⟨h, Nat.lt_of_le_of_lt (Nat.div_le_self _ _) hn,
    Nat.lt_trans (Nat.mod_lt _ (Nat.pow_pos (by decide))) h⟩

end Decimal.FixedFma
