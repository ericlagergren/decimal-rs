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

-- The runtime tail stops at the first n with binomial(2z+n, n) above the
-- working scale. Its levels k/(2z+k) telescope for any offset a = 2z:
-- product a n / product 0 n is the binomial, whose numerator and
-- denominator gain the factors a+n+1 and n+1 at each level.
theorem level (a n : Nat) :
    product a (n+1) * product 0 n * (n+1) =
      product a n * product 0 (n+1) * (a+n+1) := by
  simp only [product, Nat.zero_add]
  ac_rfl

-- The loop keeps w/2^s below the binomial. Rounding each step down
-- preserves that, so it can only ask for too many levels.
theorem accumulated (w s p q a n : Nat) (h : w*q <= p*s) :
    (w*(a+n+1)/(n+1))*((n+1)*q) <= ((a+n+1)*p)*s := by
  have d := Nat.div_mul_le_self (w*(a+n+1)) (n+1)
  calc
    _ = (w*(a+n+1)/(n+1)*(n+1))*q := by ac_rfl
    _ <= (w*(a+n+1))*q := Nat.mul_le_mul_right q d
    _ = (w*q)*(a+n+1) := by ac_rfl
    _ <= (p*s)*(a+n+1) := Nat.mul_le_mul_right _ h
    _ = _ := by ac_rfl

-- Renormalizing by k bits moves them from w to s, again rounding down.
theorem renormalized (w s p q k : Nat) (h : w*q <= p*(2^k*s)) :
    (w/2^k)*q <= p*s := by
  have d := Nat.div_mul_le_self w (2^k)
  have : (2^k)*((w/2^k)*q) <= (2^k)*(p*s) := calc
    _ = (w/2^k*2^k)*q := by ac_rfl
    _ <= w*q := Nat.mul_le_mul_right q d
    _ <= p*(2^k*s) := h
    _ = _ := by ac_rfl
  exact Nat.le_of_mul_le_mul_left this (Nat.two_pow_pos k)

-- Workspace headroom for the continued fraction's largest numerator.
theorem capacity : 512 * (10^128)^2 < 2^1024 := by decide +kernel
end Decimal.Gaussian
