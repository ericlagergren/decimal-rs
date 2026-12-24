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

-- When a reduced remainder fits a word, the low-word subtraction
-- recovers it exactly, even if the product wrapped.
theorem lowWord (n q d r b : Nat) (eq : n = q*d+r) (hr : r < b) :
    (n % b + b - (q*d) % b) % b = r := by
  rw [eq, Nat.add_mod, Nat.mod_eq_of_lt hr]
  have h := Nat.mod_lt (q*d) (show b > 0 by omega)
  by_cases small : (q*d)%b + r < b
  · rw [Nat.mod_eq_of_lt small, show (q*d)%b + r + b - (q*d)%b = r + b by omega, Nat.add_mod_right, Nat.mod_eq_of_lt hr]
  · rw [Nat.mod_eq_sub_mod (by omega : b ≤ (q*d)%b+r), Nat.mod_eq_of_lt (by omega : (q*d)%b+r-b < b), show (q*d)%b+r-b+b-(q*d)%b = r by omega, Nat.mod_eq_of_lt hr]

end Decimal.NativeProduct
