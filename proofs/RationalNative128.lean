import Std

namespace Decimal.RationalNative128

-- A low result below the first addend detects exactly one lost bit.
theorem carry (x y : Nat) (hx : x < 2^256) (hy : y < 2^256) :
    ((x+y)%2^256 < x ↔ 2^256 ≤ x+y) ∧
    (x+y)%2^256 + (if (x+y)%2^256 < x then 2^256 else 0) = x+y := by
  split <;> omega

-- If the original denominators share a factor, the accumulator fits.
-- Thus a carry never needs to participate in the second reduction.
theorem guard (a b c d g : Nat) (ha : a < 2^128) (hb : b < 2^128)
    (hc : c < 2^128) (hd : d < 2^128) (hg : 2 ≤ g) :
    a*(d/g) + c*(b/g) < 2^256 := by
  have bd (x : Nat) (hx : x < 2^128) : x/g ≤ 2^127-1 := by
    have := Nat.mul_le_mul_right (x/g) hg
    have := Nat.mul_div_le x g
    omega
  have := Nat.mul_le_mul (show a ≤ 2^128-1 by omega) (bd d hd)
  have := Nat.mul_le_mul (show c ≤ 2^128-1 by omega) (bd b hb)
  omega

theorem product (a b : Nat) (ha : a < 2^128) (hb : b < 2^128) :
    a*b < 2^256 := by
  have := Nat.mul_le_mul (show a ≤ 2^128-1 by omega) (show b ≤ 2^128-1 by omega)
  omega

end Decimal.RationalNative128
