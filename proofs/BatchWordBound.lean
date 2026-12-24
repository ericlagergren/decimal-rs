import Std

namespace Decimal.BatchWordBound

-- Includes both signed minima. Every offset selected by Offset.new
-- is strictly below a divisor in [1,10^18].
theorem noPreflight (x y offset d : Nat)
    (hx : x ≤ 2^31) (hy : y ≤ 2^31)
    (ho : offset < d) (hd : d ≤ 10^18) :
    x*y ≤ 2^62 ∧ x*y+offset < 2^63 ∧ (x*y+offset)/d < 2^63 := by
  have h := Nat.mul_le_mul hx hy
  have q := Nat.div_le_self (x*y+offset) d
  omega

end Decimal.BatchWordBound
