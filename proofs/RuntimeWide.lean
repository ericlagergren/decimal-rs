import Std

namespace Decimal.RuntimeWide

set_option exponentiation.threshold 1024

-- Both uses of the four-limb widening multiply fit the eight-limb result.
theorem capacity (x y k : Nat) (hx : x ≤ 2^255) (hy : y ≤ 2^255)
    (hk : k ≤ 76) : x*y < 2^512 ∧ x * 10^k < 2^512 := by
  constructor
  · exact Nat.lt_of_le_of_lt (Nat.mul_le_mul hx hy) (by decide)
  · exact Nat.lt_of_le_of_lt (Nat.mul_le_mul hx
      (Nat.pow_le_pow_right (by decide : 0 < 10) hk)) (by decide)

theorem beyond (x gap : Nat) (hx : 0 < x) (hg : 76 < gap) :
    2^255 < x * 10^gap := by
  calc
    2^255 < 10^77 := by decide
    _ ≤ 10^gap := Nat.pow_le_pow_right (by decide) hg
    _ ≤ x * 10^gap := by simpa using Nat.mul_le_mul_right (10^gap) hx

-- Signed low and high halves each contribute their exact two's-complement
-- value after subtracting the sign extension of the low half.
theorem short (low high : Int) (hl : 0 ≤ low ∧ low < 2^128) :
    (-2^127 ≤ high * 2^128 + low ∧ high * 2^128 + low < 2^127) ↔
    high = (if low < 2^127 then 0 else -1) := by
  split <;> omega

-- A signed leading nibble outside {-1, 0} leaves at least 2^252
-- in absolute value, even if all remaining bits oppose the sign.
theorem leading (top rest y f : Int) (hr : 0 ≤ rest ∧ rest < 2^252)
    (ht : top < -1 ∨ 0 < top) (hy : -2^255 ≤ y ∧ y < 2^255) (hf : 10 ≤ f) :
    let x := top * 2^252 + rest
    (x * f < y ↔ top < 0) ∧ (y < x * f ↔ 0 < top) := by
  dsimp only
  rcases ht with h | h
  · have := Int.mul_le_mul_of_nonpos_left (show top * 2^252 + rest ≤ 0 by omega) hf
    omega
  · have := Int.mul_le_mul_of_nonneg_left hf (show 0 ≤ top * 2^252 + rest by omega)
    omega

end Decimal.RuntimeWide
