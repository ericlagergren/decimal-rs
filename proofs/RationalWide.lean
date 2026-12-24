import Std

namespace Decimal.RationalWide

-- Both terms may have the minimum signed numerator.
theorem capacity (a b c d : Nat) (ha : a ≤ 2^255) (hc : c ≤ 2^255)
    (hb : b ≤ 2^256-1) (hd : d ≤ 2^256-1) :
    a*d+c*b < 2^512 := by
  exact Nat.lt_of_le_of_lt (Nat.add_le_add (Nat.mul_le_mul ha hd)
    (Nat.mul_le_mul hc hb)) (by decide +kernel)

end Decimal.RationalWide
