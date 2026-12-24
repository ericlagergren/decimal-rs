import Std

namespace Decimal.RationalSquareLeaf

-- Appending a high word adds its diagonal and one new row twice.
theorem row (x w B : Nat) :
    (x+B*w)*(x+B*w) = x*x + 2*(B*w*x) + B*w*(B*w) := by
  rw [Nat.add_mul, Nat.mul_add x, Nat.mul_add (B*w), Nat.mul_comm x (B*w)]
  omega

-- Neither pass can send a carry beyond the sixteenth word.
theorem passes (x triangle diagonal : Nat) (hx : x < 2^512)
    (h : x*x = 2*triangle + diagonal) :
    (2*triangle)/2^1024 = 0 ∧ (2*triangle + diagonal)/2^1024 = 0 := by
  have := Nat.mul_le_mul (show x ≤ 2^512-1 by omega) (show x ≤ 2^512-1 by omega)
  omega

-- The same add-with-carry recurrence implements both passes.
theorem emit (a b c : Nat) (ha : a < 2^64) (hb : b < 2^64) (hc : c ≤ 1) :
    let t := a+b+c
    t/2^64 ≤ 1 ∧ t%2^64 + 2^64*(t/2^64) = a+b+c := by
  dsimp
  omega

end Decimal.RationalSquareLeaf
