import Std

namespace Decimal.RationalNative

-- Each cofactor is bounded by its original component. This applies
-- equally after exchanging the right components for a quotient.
theorem capacity (a b g h k : Nat) (ha : a < 2^k) (hb : b < 2^k) :
    a/g * (b/h) < 2^(k+k) := by
  rw [Nat.pow_add]
  exact Nat.mul_lt_mul_of_lt_of_lt
    (Nat.lt_of_le_of_lt (Nat.div_le_self _ _) ha)
    (Nat.lt_of_le_of_lt (Nat.div_le_self _ _) hb)

end Decimal.RationalNative
