import Std

namespace Decimal.RationalKaratsuba

theorem middle (a b c d : Int) :
    a*c + b*d + (a-b)*(d-c) = a*d + b*c := by
  rw [Int.sub_mul, Int.mul_sub, Int.mul_sub]
  omega

theorem product (a b c d B : Int) :
    (a+B*b)*(c+B*d) =
    a*c + B*(a*c + b*d + (a-b)*(d-c)) + B*B*(b*d) := by
  rw [middle, Int.add_mul, Int.mul_add a, Int.mul_add (B*b),
    Int.mul_left_comm a B, Int.mul_assoc B b c, Int.mul_assoc B b (B*d),
    Int.mul_left_comm b B, ← Int.mul_assoc B B, Int.mul_add B]
  omega

theorem bound (a b c d B : Nat) (ha : a < B) (hb : b < B)
    (hc : c < B) (hd : d < B) : a*d+b*c < 2*(B*B) := by
  have := Nat.mul_lt_mul_of_lt_of_lt ha hd
  have := Nat.mul_lt_mul_of_lt_of_lt hb hc
  omega

-- The high bit is XOR for both adjustment signs. A carry from the
-- addition requires top=0. A borrow from subtraction requires top=1.
theorem noDoubleCarry (l t B : Nat) (h : B+l+t < 2*B) : l+t < B := by omega

theorem noUnderflow (l t : Nat) (h : 0 ≤ (l:Int)-t) : t ≤ l := by omega

theorem borrow (l t B : Nat) (h : l < t) (ht : t < B) :
    B+l-t < B ∧ B+l-t+t = B+l := by omega

theorem row (x y c v : Nat) (hx : x < 2^64) (hy : y < 2^64)
    (hc : c < 2^64) (hv : v < 2^64) : x*y+c+v < 2^128 := by
  have := Nat.mul_le_mul (show x ≤ 2^64-1 by omega) (show y ≤ 2^64-1 by omega)
  omega

end Decimal.RationalKaratsuba
