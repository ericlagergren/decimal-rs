import Std

namespace Decimal.NativeProduct

-- The largest result magnitude L includes MIN. Every supported rounding
-- mode returns either the truncated magnitude or its successor. A product
-- outside the native workspace therefore cannot round back into range.
theorem reject (m d limit cap rounded : Nat) (hd : 0 < d)
    (select : (limit+1)*d ≤ cap) (overflow : cap ≤ m)
    (mode : m/d ≤ rounded) : limit < rounded :=
  Nat.lt_of_succ_le (Nat.le_trans
    ((Nat.le_div_iff_mul_le hd).mpr (Nat.le_trans select overflow)) mode)

-- Check both ends of the dispatch intervals at kernel reduction time.
theorem widths :
    (2^63+1)*10^19 < 2^128 ∧ (2^63+1)*10^20 ≥ 2^128 ∧
    (2^95+1)*10^9 < 2^128 ∧ (2^95+1)*10^10 ≥ 2^128 ∧
    (2^127+1)*10 ≥ 2^128 := by decide +kernel

end Decimal.NativeProduct
