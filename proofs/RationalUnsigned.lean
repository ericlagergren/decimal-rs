import Std

namespace Decimal.RationalUnsigned

-- One column of the fused update. A signed carry in [-K,K] and
-- unsigned products with multipliers at most K yield another such carry.
theorem bounds (x y a b : Nat) (c : Int)
    (hx : x < 2^64) (hy : y < 2^64) (ha : a < 2^63) (hb : b < 2^63)
    (hc : -(2^63-1) ≤ c ∧ c ≤ 2^63-1) :
    let t := ((x*a : Nat) : Int) - (y*b : Nat) + c;
    -(2^127) < t ∧ t < 2^127 ∧
    -(2^63-1) ≤ t / 2^64 ∧ t / 2^64 ≤ 2^63-1 := by
  have h := Nat.mul_le_mul (show x ≤ 2^64-1 by omega) (show a ≤ 2^63-1 by omega)
  have k := Nat.mul_le_mul (show y ≤ 2^64-1 by omega) (show b ≤ 2^63-1 by omega)
  dsimp only
  omega

-- Applying the row to all limbs is the same as emitting the low
-- digit and propagating the floor carry to the remaining limbs.
theorem emit (x y a b c u v : Int) :
    let t := a*x-b*y+c
    a*(x+2^64*u)-b*(y+2^64*v)+c =
      t%2^64 + 2^64*(a*u-b*v+t/2^64) := by
  dsimp only
  rw [Int.mul_add a, Int.mul_add b, Int.mul_left_comm a (2^64),
      Int.mul_left_comm b (2^64)]
  omega

end Decimal.RationalUnsigned
