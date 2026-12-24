import Std
namespace Decimal.RationalBounds

-- For unimodular neighbors an interior fraction requires BOTH coordinate
-- sums, so exceeding either budget excludes every interior point.
theorem exclusion (p q u v x y m n : Int) (hp : 0 ≤ p) (hu : 0 ≤ u)
    (hq : 0 ≤ q) (hv : 0 ≤ v) (h : u*q-p*v = 1)
    (l : p*y < x*q) (r : x*v < u*y) (cap : m < p+u ∨ n < q+v) :
    m < x ∨ n < y := by
  have a := Int.mul_le_mul_of_nonneg_left (show 1 ≤ u*y-x*v by omega) hp
  have b := Int.mul_le_mul_of_nonneg_left (show 1 ≤ x*q-p*y by omega) hu
  have c := Int.mul_le_mul_of_nonneg_left (show 1 ≤ u*y-x*v by omega) hq
  have d := Int.mul_le_mul_of_nonneg_left (show 1 ≤ x*q-p*y by omega) hv
  have e := congrArg (fun t => t*x) h
  have f := congrArg (fun t => t*y) h
  simp only [Int.mul_one, Int.mul_sub, Int.sub_mul, Int.one_mul,
    Int.mul_assoc, Int.mul_left_comm, Int.mul_comm] at a b c d e f
  omega
end Decimal.RationalBounds
