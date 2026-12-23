import Std

namespace Decimal.Fraction

-- Each new column reverses the determinant, starting from ±1.
theorem adjacent (p q u v a : Int) :
    (a*p+u)*q - (a*q+v)*p = u*q-v*p := by
  rw [Int.add_mul, Int.add_mul, Int.mul_assoc, Int.mul_assoc,
      Int.mul_comm p q]
  omega

-- At the cap, k is the largest admissible partial quotient.
theorem budget (m v q : Nat) (hv : v ≤ m) (hq : 0 < q) :
    let k := (m-v)/q
    v+k*q ≤ m ∧ m < v+k*q+q := by
  dsimp
  have h := Nat.mod_add_div (m-v) q
  rw [Nat.mul_comm q] at h
  have r := Nat.mod_lt (m-v) hq
  omega

-- If p/q < x/y < u/v and the endpoints are Farey neighbors then
-- the intervening denominator is at least q+v.
theorem interior (p q u v x y : Int) (hq : 0 < q) (hv : 0 < v)
    (h : u*q-p*v = 1) (l : p*y < x*q) (r : x*v < u*y) :
    q+v ≤ y := by
  have a := Int.mul_le_mul_of_nonneg_left (show 1 ≤ u*y-x*v by omega) (show 0 ≤ q by omega)
  have b := Int.mul_le_mul_of_nonneg_left (show 1 ≤ x*q-p*y by omega) (show 0 ≤ v by omega)
  have c := congrArg (fun t => t*y) h
  simp only [Int.mul_one, Int.mul_sub, Int.sub_mul, Int.one_mul,
    Int.mul_assoc, Int.mul_left_comm, Int.mul_comm] at a b c
  omega

-- The implementation compares n*q to r*(bound+k*q) rather than
-- subtracting the intermediate residual before multiplication.
theorem compare (n r k q bound : Int) :
    (n-k*r)*q - r*bound = n*q - r*(bound+k*q) := by
  rw [Int.sub_mul, Int.mul_add, Int.mul_comm k r, Int.mul_assoc]
  omega

end Decimal.Fraction
