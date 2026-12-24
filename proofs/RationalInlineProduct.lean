import Std

namespace Decimal.RationalInlineProduct

theorem word (a b : Nat) (ha : a < 2^64) (hb : b < 2^64) :
    a*b < 2^128 := by
  have := Nat.mul_le_mul (show a ≤ 2^64-1 by omega) (show b ≤ 2^64-1 by omega)
  omega

-- Only the first four words of the fixed-width product can be nonzero.
theorem upper (a b : Nat) (ha : a < 2^128) (hb : b < 2^128) :
    (a*b)/2^256 = 0 := by
  have := Nat.mul_le_mul (show a ≤ 2^128-1 by omega) (show b ≤ 2^128-1 by omega)
  omega

-- Select the inline representation exactly when both upper words vanish.
theorem promote (a b c d : Nat) (ha : a < 2^64) (hb : b < 2^64) :
    let v := a + 2^64*(b + 2^64*(c + 2^64*d))
    (v < 2^128 ↔ c = 0 ∧ d = 0) ∧ v%2^128 = a+2^64*b := by
  dsimp
  omega

end Decimal.RationalInlineProduct
