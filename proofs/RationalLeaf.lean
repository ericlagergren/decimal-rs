import Std

namespace Decimal.RationalLeaf

-- Positive diagonal orientation. Negating either matrix reverses both
-- output signs, so a single parity bit suffices for every composition.
theorem column (a b c d x y : Int) :
    a*x + (-b)*(-y) = a*x+b*y ∧
    (-c)*x+d*(-y) = -(c*x+d*y) := by
  rw [Int.neg_mul_neg, Int.neg_mul, Int.mul_neg]
  omega

theorem toggle (a b x y : Int) :
    (-a)*x+(-b)*y = -(a*x+b*y) ∧
    a*(-x)+b*(-y) = -(a*x+b*y) := by
  rw [Int.neg_mul, Int.neg_mul, Int.mul_neg, Int.mul_neg]
  omega

theorem bounds (x y a b c : Nat)
    (hx : x < 2^64) (hy : y < 2^64) (ha : a < 2^63) (hb : b < 2^63)
    (hc : c < 2^64) :
    a*x+b*y+c < 2^128 ∧ (a*x+b*y+c)/2^64 < 2^64 := by
  have h := Nat.mul_le_mul (show x ≤ 2^64-1 by omega) (show a ≤ 2^63-1 by omega)
  have k := Nat.mul_le_mul (show y ≤ 2^64-1 by omega) (show b ≤ 2^63-1 by omega)
  rw [Nat.mul_comm a x, Nat.mul_comm b y]
  omega

theorem emit (x y a b c u v : Nat) :
    let t := a*x+b*y+c
    a*(x+2^64*u)+b*(y+2^64*v)+c =
      t%2^64 + 2^64*(a*u+b*v+t/2^64) := by
  dsimp only
  rw [Nat.mul_add a, Nat.mul_add b, Nat.mul_left_comm a (2^64),
      Nat.mul_left_comm b (2^64)]
  omega

end Decimal.RationalLeaf
