import Std

namespace Decimal.RationalProductRow

-- If the top words differ they determine the unsigned ordering.
-- The equal case needs comparison of the lower words.
theorem compareTop (a b x y B : Nat) (hx : x < B) (hy : y < B) :
    a*B+x < b*B+y ↔ a < b ∨ (a = b ∧ x < y) := by
  rcases Nat.lt_trichotomy a b with h|h|h
  · have := Nat.mul_le_mul_right B (show a+1 ≤ b by omega)
    rw [Nat.add_mul, Nat.one_mul] at this
    omega
  · subst b
    omega
  · have := Nat.mul_le_mul_right B (show b+1 ≤ a by omega)
    rw [Nat.add_mul, Nat.one_mul] at this
    omega

-- A row step appends the emitted word to the accumulated low part.
-- P is the weight of the next column and v the old accumulator word.
theorem rowStep (P X x y v A R c : Nat)
    (h : R+P*c = X*y+A) :
    let t := x*y + v + c
    R + P*(t%2^64) + P*2^64*(t/2^64) = (X+P*x)*y+(A+P*v) := by
  dsimp
  rw [Nat.add_assoc, Nat.mul_assoc P, ← Nat.mul_add, Nat.mod_add_div]
  rw [Nat.mul_add, Nat.mul_add, Nat.add_mul, ← Nat.mul_assoc P x]
  omega

theorem noOverflow (x y z c : Nat)
    (hx : x < 2^64) (hy : y < 2^64) (hz : z < 2^64) (hc : c < 2^64) :
    x*y + z + c < 2^128 ∧ (x*y + z + c)/2^64 < 2^64 := by
  have := Nat.mul_le_mul (show x ≤ 2^64-1 by omega) (show y ≤ 2^64-1 by omega)
  omega

end Decimal.RationalProductRow
