import Std

namespace Decimal.RationalSmall64

-- Dividing both denominators by a non-unit leaves room for the sum.
theorem reduced (a b c d g : Nat) (ha : a < 2^64) (hb : b < 2^64)
    (hc : c < 2^64) (hd : d < 2^64) (hg : 2 ≤ g) :
    a*(d/g) + c*(b/g) < 2^128 := by
  have bd (x : Nat) (hx : x < 2^64) : x/g ≤ 2^63-1 := by
    have := Nat.mul_le_mul_right (x/g) hg
    have := Nat.mul_div_le x g
    omega
  have := Nat.mul_le_mul (show a ≤ 2^64-1 by omega) (bd d hd)
  have := Nat.mul_le_mul (show c ≤ 2^64-1 by omega) (bd b hb)
  omega

theorem signed (a b c d : Nat) (ha : a ≤ 2^63) (hb : b < 2^64)
    (hc : c ≤ 2^63) (hd : d < 2^64) : a*d+c*b < 2^128 := by
  have := Nat.mul_le_mul ha (show d ≤ 2^64-1 by omega)
  have := Nat.mul_le_mul hc (show b ≤ 2^64-1 by omega)
  omega

-- A single bit above the low pair reconstructs any overflowing sum.
theorem carry (x y : Nat) (hx : x < 2^128) (hy : y < 2^128) (h : 2^128 ≤ x+y) :
    (x+y)%2^128 + 2^128 = x+y := by omega

end Decimal.RationalSmall64
