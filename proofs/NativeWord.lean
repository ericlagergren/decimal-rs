import Std

namespace Decimal.NativeWord

-- When a reduced remainder fits a word, the low-word subtraction
-- recovers it exactly, even if the product wrapped.
theorem lowWord (n q d r b : Nat) (eq : n = q*d+r) (hr : r < b) :
    (n % b + b - (q*d) % b) % b = r := by
  rw [eq, Nat.add_mod, Nat.mod_eq_of_lt hr]
  have h := Nat.mod_lt (q*d) (show b > 0 by omega)
  by_cases small : (q*d)%b + r < b
  · rw [Nat.mod_eq_of_lt small, show (q*d)%b + r + b - (q*d)%b = r + b by omega, Nat.add_mod_right, Nat.mod_eq_of_lt hr]
  · rw [Nat.mod_eq_sub_mod (by omega : b ≤ (q*d)%b+r), Nat.mod_eq_of_lt (by omega : (q*d)%b+r-b < b), show (q*d)%b+r-b+b-(q*d)%b = r by omega, Nat.mod_eq_of_lt hr]

end Decimal.NativeWord
