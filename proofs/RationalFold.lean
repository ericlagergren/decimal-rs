import Std

namespace Decimal.RationalFold

-- In either order the two residuals r,t reconstruct y and x with
-- nonnegative coefficients, retaining the inverse bound of the block.
theorem split (x y r t q : Nat) (hx : x = q*y+r) (hy : y = r+t) :
    x = (q+1)*r+q*t ∧ Nat.gcd r t = Nat.gcd x y := by
  constructor
  · rw [hx,hy,Nat.mul_add,Nat.add_mul,Nat.one_mul]
    omega
  · rw [hx,Nat.add_comm (q*y),Nat.gcd_add_mul_right_left,hy]
    simp

-- When r is larger, one ordinary division has already determined
-- the next quotient and remainder.
theorem one (y r t : Nat) (hy : y = r+t) (ht : t < r) :
    y/r = 1 ∧ y%r = t := by
  have hr : 0 < r := by omega
  rw [hy,Nat.add_div_left _ hr,Nat.div_eq_of_lt ht,Nat.add_mod_left,Nat.mod_eq_of_lt ht]
  simp

-- The update is one elementary row operation followed by the subtraction
-- of the new row. Sorting only changes the sign of this determinant.
theorem det (a b c d q : Int) :
    (a-q*c)*(d-(b-q*d))-(b-q*d)*(c-(a-q*c)) = a*d-b*c := by
  rw [Int.mul_sub (a-q*c) d,Int.mul_sub (b-q*d) c,Int.mul_comm (b-q*d) (a-q*c)]
  rw [Int.sub_mul a,Int.sub_mul b,Int.mul_assoc q,Int.mul_assoc q,Int.mul_comm d c]
  omega

end Decimal.RationalFold
