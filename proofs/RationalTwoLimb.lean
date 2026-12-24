import Std

namespace Decimal.RationalTwoLimb

-- A row (p,q) of the nonnegative inverse before the step represents
-- z = p*x + q*y. Substituting x = k*y + r gives its next row.
theorem inverse (p q k y r : Nat) :
    p*(k*y+r)+q*y = (q+p*k)*y+p*r := by
  rw [Nat.mul_add, Nat.add_mul, Nat.mul_assoc]
  omega

-- The entries of the inverse are the unsigned entries of the
-- unimodular forward transform in permuted order.
theorem coefficient (p q x y : Nat) (hx : 2^33 ≤ x) (hy : 2^33 ≤ y)
    (h : p*x+q*y < 2^64) : p < 2^31 ∧ q < 2^31 := by
  have := Nat.mul_le_mul_left p hx
  have := Nat.mul_le_mul_left q hy
  omega

theorem composition (a b c d : Nat) (ha : a < 2^31) (hb : b < 2^31)
    (hc : c < 2^31) (hd : d < 2^31) : a*b+c*d < 2^63 := by
  have h := Nat.mul_lt_mul_of_lt_of_lt ha hb
  have g := Nat.mul_lt_mul_of_lt_of_lt hc hd
  omega

-- Each transformed prefix is positive even with arbitrary signed
-- suffixes less than two units in magnitude.
theorem window (r u v s a b : Int) (hr : 2^33 ≤ r) (hs : 0 < s)
    (hu : -(2^31) < u ∧ u < 2^31) (hv : -(2^31) < v ∧ v < 2^31)
    (ha : -2*s ≤ a ∧ a ≤ 2*s) (hb : -2*s ≤ b ∧ b ≤ 2*s) :
    0 < r*s+u*a+v*b := by
  have bound (x y : Int) (hx : -(2^31) < x ∧ x < 2^31)
      (hy : -2*s ≤ y ∧ y ≤ 2*s) : -(2^32)*s < x*y := by
    have lo := Int.mul_lt_mul_of_pos_right hx.1 hs
    have hi := Int.mul_lt_mul_of_pos_right hx.2 hs
    by_cases sign : 0 ≤ x
    · have h := Int.mul_le_mul_of_nonneg_left hy.1 sign
      rw [Int.mul_left_comm] at h
      omega
    · have h := Int.mul_le_mul_of_nonpos_left (by omega : x ≤ 0) hy.2
      rw [Int.mul_left_comm x 2] at h
      omega
  have hp := bound u a hu ha
  have hq := bound v b hv hb
  have := Int.mul_le_mul_of_nonneg_right hr (by omega : 0 ≤ s)
  omega

theorem recombine (x y p q a b c d : Int) :
    p*(a*x+b*y)+q*(c*x+d*y) = (p*a+q*c)*x+(p*b+q*d)*y := by
  simp only [Int.mul_add, Int.add_mul, Int.mul_assoc]
  omega

end Decimal.RationalTwoLimb
