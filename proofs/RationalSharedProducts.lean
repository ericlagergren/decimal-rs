import Std

namespace Decimal.RationalSharedProducts

-- Extend a little-endian stream by one word, or by its two halves.
theorem pair (x hi : Nat) :
    x%2^32 + 2^32*(x/2^32 + 2^32*hi) = x + 2^64*hi := by omega

-- Each eight-word unrolled region uses exactly its own indices.
theorem region (i j n : Nat) (hi : i < n) (hj : j < 8) :
    8*i+j < 8*n ∧ (8*i+j)/8=i ∧ (8*i+j)%8=j := by omega

-- The numerator can be multiplied directly. Neither numerator can
-- cancel a factor of the shared denominator squared.
theorem common (a b d : Nat) (ha : Nat.gcd d a = 1) (hb : Nat.gcd d b = 1) :
    Nat.gcd (a*b) (d*d) = 1 := by
  have h : Nat.gcd (a*b) d = 1 := by
    rw [Nat.gcd_comm, Nat.gcd_mul_right_right_of_gcd_eq_one ha, hb]
  rw [Nat.gcd_mul_right_right_of_gcd_eq_one h, h]

end Decimal.RationalSharedProducts
