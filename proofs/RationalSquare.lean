import Std

namespace Decimal.RationalSquare

-- Extend an already decomposed square with one new weighted limb.
theorem extend (s diag off x : Nat) (h : s*s = diag + 2*off) :
    (s+x)*(s+x) = (diag+x*x) + 2*(off+s*x) := by
  rw [Nat.add_mul, Nat.mul_add, Nat.mul_add, Nat.mul_comm x s, h, Nat.mul_add 2]
  omega

-- The largest multiply-accumulate fits in two words.
theorem row (x y v c : Nat) (hx : x < 2^64) (hy : y < 2^64)
    (hv : v < 2^64) (hc : c < 2^64) : x*y+v+c < 2^128 := by
  have h := Nat.mul_le_mul (show x ≤ 2^64-1 by omega) (show y ≤ 2^64-1 by omega)
  omega

theorem mergeDigit (x y c : Nat) (hx : x < 2^64) (hy : y < 2^64)
    (hc : c ≤ 2) : (2*x+y+c)/2^64 ≤ 2 := by omega

theorem mergePair (x y a b c : Nat) :
    let lo := 2*x+a+c
    let hi := 2*y+b+lo/2^64
    2*(x+2^64*y)+(a+2^64*b)+c =
      lo%2^64+2^64*(hi%2^64)+2^128*(hi/2^64) := by
  dsimp
  omega

-- If a denominator is shared, neither cross pair can cancel.
-- Swapping numerator and denominator gives the shared numerator case.
theorem reduced (a b d : Nat) (ha : Nat.gcd d a = 1) (hb : Nat.gcd d b = 1) :
    Nat.gcd (d*d) (a*b) = 1 := by
  have h : Nat.gcd (a*b) d = 1 := by
    rw [Nat.gcd_comm, Nat.gcd_mul_right_right_of_gcd_eq_one ha, hb]
  rw [Nat.gcd_comm, Nat.gcd_mul_right_right_of_gcd_eq_one h, h]

end Decimal.RationalSquare
