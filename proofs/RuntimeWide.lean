import Std

namespace Decimal.RuntimeWide

set_option exponentiation.threshold 1024

-- Both uses of the four-limb widening multiply fit the eight-limb result.
theorem capacity (x y k : Nat) (hx : x ≤ 2^255) (hy : y ≤ 2^255)
    (hk : k ≤ 76) : x*y < 2^512 ∧ x * 10^k < 2^512 := by
  constructor
  · exact Nat.lt_of_le_of_lt (Nat.mul_le_mul hx hy) (by decide)
  · exact Nat.lt_of_le_of_lt (Nat.mul_le_mul hx
      (Nat.pow_le_pow_right (by decide : 0 < 10) hk)) (by decide)

theorem beyond (x gap : Nat) (hx : 0 < x) (hg : 76 < gap) :
    2^255 < x * 10^gap := by
  calc
    2^255 < 10^77 := by decide
    _ ≤ 10^gap := Nat.pow_le_pow_right (by decide) hg
    _ ≤ x * 10^gap := by simpa using Nat.mul_le_mul_right (10^gap) hx

end Decimal.RuntimeWide
