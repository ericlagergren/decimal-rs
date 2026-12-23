import Std

namespace Decimal.FixedDivision

set_option exponentiation.threshold 512

-- The guard on each block of at most 19 decimal places accepts exactly
-- the products that fit in the eight-word numerator.
theorem expansion (m d : Nat) (hd : 0 < d) :
    m ≤ (2^512-1)/d ↔ m*d < 2^512 := by
  rw [Nat.le_div_iff_mul_le hd]
  omega

-- The full numerator after N successful expansions is the original
-- magnitude scaled by the sum of the block lengths.
theorem block (m n k : Nat) :
    m * 10^n * 10^k = m * 10^(n+k) := by
  rw [Nat.pow_add, Nat.mul_assoc]

-- No positive nonzero input can accept the next power (10^155).
theorem impossible (m n : Nat) (hm : 0 < m) (hn : 155 ≤ n) :
    2^512 ≤ m * 10^n := by
  calc
    2^512 ≤ 10^155 := by decide +kernel
    _ ≤ 10^n := Nat.pow_le_pow_right (by decide) hn
    _ ≤ m * 10^n := by simpa using Nat.mul_le_mul_right (10^n) hm

-- A positive divisor of an integer step count cannot increase the
-- magnitude beyond the input even when the count rounds up.
theorem count (m d : Nat) (hd : 0 < d) :
    m/d + (if m%d = 0 then 0 else 1) ≤ m := by
  by_cases h : m%d = 0
  · rw [if_pos h, Nat.add_zero]
    exact Nat.div_le_self m d
  · have hj := Nat.div_add_mod m d
    have hh : m/d ≤ d*(m/d) := by simpa using Nat.mul_le_mul_right (m/d) hd
    rw [if_neg h]
    omega

end Decimal.FixedDivision
