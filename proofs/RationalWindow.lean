import Std

namespace Decimal.RationalWindow

-- At the common leading scale, replacing the low half of a word
-- displaces the integer part by strictly less than 2^32.
theorem initial (u a b : Nat) (ha : a < 2^32) (hb : b < 2^32) :
    u*2^32+a < u*2^32+b+2^32 ∧ u*2^32+b < u*2^32+a+2^32 := by omega

theorem order (a b x y n : Nat) (hn : n ≤ 30)
    (ha : x ≤ a + 2^32 + n) (hb : b ≤ y + 2^32 + n)
    (gap : y + 2^34 ≤ x) : b < a := by omega

-- a and b are the floors at the common scale. Subtraction borrows
-- at most one from the discarded fractions. Dividing by d ≥ 2
-- increases the error bound by at most one unit.
theorem error (a b x y d e q r : Nat) (hd : 2 ≤ d)
    (ha : x ≤ a+e) (hb : b ≤ y+e) (hc : a ≤ x+e) (hf : y ≤ b+e)
    (hq : d*q + b ≤ a) (hs : a ≤ d*q + b + d)
    (hr : d*r + y ≤ x) (ht : x < d*r + y + d) :
    q ≤ r + (e+1) ∧ r ≤ q + (e+1) := by
  have min := Nat.mul_le_mul_right e hd
  constructor
  · apply Classical.byContradiction
    intro h
    have := Nat.mul_le_mul_left d (show r + e + 2 ≤ q by omega)
    simp only [Nat.mul_add, Nat.mul_two] at this
    omega
  · apply Classical.byContradiction
    intro h
    have := Nat.mul_le_mul_left d (show q + e + 2 ≤ r by omega)
    simp only [Nat.mul_add, Nat.mul_two] at this
    omega

-- Exact low bits survive the shift. The quotient remains odd whenever
-- the approximate quotient is odd and the residual modulus is even.
theorem low (t m q r z : Int) (ht : 0 < t)
    (h : t*q - t*r = t*(2*m)*z) (odd : r % 2 = 1) :
    q-r = 2*m*z ∧ q % 2 = 1 := by
  rw [← Int.mul_sub, Int.mul_assoc t] at h
  have e := Int.eq_of_mul_eq_mul_left (show t ≠ 0 by omega) h
  rw [Int.mul_assoc] at e
  constructor
  · rw [Int.mul_assoc]
    exact e
  · omega

-- One row is subtracted and the untouched row's denominator is raised.
theorem transform (a b c d x y t : Int) :
    (a-c)*x+(b-d)*y = (a*x+b*y)-(c*x+d*y) ∧
    (t*c)*x+(t*d)*y = t*(c*x+d*y) := by
  have swap (p q r s : Int) : p-q+(r-s) = (p+r)-(q+s) := by omega
  constructor
  · rw [Int.sub_mul, Int.sub_mul, swap]
  · rw [Int.mul_add t, Int.mul_assoc, Int.mul_assoc]

theorem decode (a b : Int) (ha : -2^30 ≤ a) (ha' : a ≤ 2^30)
    (hb : -2^30 ≤ b) (hb' : b ≤ 2^30) :
    let row := a+2^32*b;
    -2^63 ≤ row ∧ row < 2^63 ∧ (row+2^31)%2^32-2^31 = a ∧
    (row-a)/2^32 = b := by
  dsimp
  omega

end Decimal.RationalWindow
