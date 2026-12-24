import Std

namespace Decimal.RationalBlockSquare

-- A square always subtracts the difference product, for either ordering.
theorem middle (x y : Int) :
    x*x + y*y - (x-y)*(x-y) = x*y + x*y := by
  rw [Int.sub_mul, Int.mul_sub, Int.mul_sub, Int.mul_comm y x]
  omega

theorem order (x y : Int) : (x-y)*(x-y) = (y-x)*(y-x) := by
  rw [show y-x = -(x-y) by omega, Int.neg_mul_neg]

theorem diagonal (x c : Nat) (hx : x < 2^64) (hc : c ≤ 2) :
    x*x+c < 2^128 := by
  have t := show x ≤ 2^64-1 by omega
  have := Nat.mul_le_mul t t
  omega

-- The top bit lost to the left shift and the carry from adding
-- the diagonal account for all excess over the current pair.
theorem emit (p d : Nat) (hp : p < 2^128) (hd : d < 2^128) :
    let s := (2*p)%2^128 + d
    let k := p/2^127 + s/2^128
    k ≤ 2 ∧ s%2^128 + 2^128*k = 2*p+d := by
  dsimp
  omega

end Decimal.RationalBlockSquare
