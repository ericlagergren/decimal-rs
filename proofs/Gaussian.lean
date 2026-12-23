import Std

namespace Decimal.Gaussian

-- Clearing denominators in two evaluations of x + k/(2d)
-- leaves exactly k times the old width. The remaining positive
-- factors account for contraction and reversal of the interval.
theorem step (x k a b : Int) :
    (2*x*a+k)*b - (2*x*b+k)*a = k*(b-a) := by
  simp only [Int.add_mul, Int.mul_add, Int.mul_sub, Int.mul_assoc, Int.mul_left_comm, Int.mul_comm]
  omega

-- At x >= 8, 2*x*d + k >= 128+k for every denominator d >= x.
theorem contraction (x d k : Nat) (hx : 8 ≤ x) (hd : x ≤ d) :
    128+k ≤ 2*x*d+k := by
  have h := Nat.mul_le_mul (Nat.mul_le_mul_left 2 hx) (Nat.le_trans hx hd)
  omega

-- The first 512 factors k/(128+k) telescope into this ratio.
def product (offset : Nat) : Nat → Nat
  | 0 => 1
  | n+1 => (offset+n+1)*product offset n

theorem depth : 10^110 * product 0 512 < product 128 512 := by native_decide

-- Workspace headroom for the continued fraction's largest numerator.
theorem capacity : 512 * (10^128)^2 < 2^1024 := by decide +kernel
end Decimal.Gaussian
