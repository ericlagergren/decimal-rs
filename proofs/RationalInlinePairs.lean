import Std

namespace Decimal.RationalInlinePairs

-- Both products fit four words even when all three inputs are maximal.
theorem capacity (a b d : Nat) (ha : a < 2^128) (hb : b < 2^128)
    (hd : d < 2^128) : a*b < 2^256 ∧ d*d < 2^256 := by
  have mul (x y : Nat) (hx : x < 2^128) (hy : y < 2^128) : x*y < 2^256 := by
    have := Nat.mul_le_mul (show x ≤ 2^128-1 by omega) (show y ≤ 2^128-1 by omega)
    omega
  exact ⟨mul a b ha hb, mul d d hd hd⟩

-- The native tag is used iff neither upper half contributes. The
-- double-width tag must survive reciprocal selection unchanged.
theorem native (a b c d : Nat) (ha : a < 2^128) (hc : c < 2^128) :
    (a+2^128*b < 2^128 ∧ c+2^128*d < 2^128) ↔ (d = 0 ∧ b = 0) := by omega

-- A zero numerator forces the other factor's denominator to one.
-- The double-width case can therefore never represent negative zero.
theorem zero (a b d : Nat) (ha : Nat.gcd d a = 1) (hb : Nat.gcd d b = 1)
    (h : a*b = 0) : d*d = 1 := by
  rcases Nat.mul_eq_zero.mp h with h | h
  · subst a
    simp at ha
    simp [ha]
  · subst b
    simp at hb
    simp [hb]

end Decimal.RationalInlinePairs
