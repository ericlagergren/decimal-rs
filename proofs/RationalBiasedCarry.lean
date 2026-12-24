import Std

namespace Decimal.RationalBiasedCarry

-- Complementing the subtrahend and starting with the bias b produces
-- precisely the old low digit and a bias of b in the next carry.
theorem step (x y a b c : Int) :
    x*a + (2^64-1-y)*b + (c+b) =
    (x*a-y*b+c) + 2^64*b := by
  rw [Int.sub_mul, Int.sub_mul, Int.one_mul]
  omega

theorem digit (r b : Int) :
    (r + 2^64*b) % 2^64 = r % 2^64 ∧
    (r + 2^64*b) / 2^64 = r / 2^64 + b := by omega

-- Inductive invariant. The bias starts at b and the two multipliers
-- are strictly below 2^63. Neither unsigned addition can overflow.
theorem fit (x y a b k : Nat) (hx : x < 2^64) (_hy : y < 2^64)
    (ha : a < 2^63) (hb : b < 2^63) (hk : k ≤ a+b) :
    let r := x*a + (2^64-1-y)*b + k
    r < 2^128 ∧ r / 2^64 ≤ a+b := by
  have := Nat.mul_le_mul_right a (show x ≤ 2^64-1 by omega)
  have := Nat.mul_le_mul_right b (show 2^64-1-y ≤ 2^64-1 by omega)
  dsimp only
  omega

end Decimal.RationalBiasedCarry
