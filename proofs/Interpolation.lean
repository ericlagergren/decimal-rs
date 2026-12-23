import Std
namespace Decimal.Interpolation

-- Exact alternating weights have the same numerator and denominator
-- as interpolation using explicit coordinate differences.
theorem expansion (a b x u v : Int) :
    (b-x+x-a = b-a) ∧
    (u*b-u*x+v*x-v*a = u*(b-x)+v*(x-a)) := by
  rw [Int.mul_sub, Int.mul_sub]
  omega

-- Linear data are reproduced at any coordinate, including extrapolation.
theorem affine (a b x m c : Int) :
    (m*a+c)*(b-x)+(m*b+c)*(x-a) = (m*x+c)*(b-a) := by
  simp only [Int.mul_sub, Int.add_mul, Int.mul_add, Int.mul_assoc, Int.mul_comm, Int.mul_left_comm]
  omega
end Decimal.Interpolation
