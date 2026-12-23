import Std

namespace Decimal.Constants

-- The generated constants truncate at 128 places. These lemmas check
-- storage and the transfer to shorter decimal prefixes, conditional on
-- the generator's truncation contract.
theorem capacity : 4*10^128 < 2^512 := by decide +kernel

theorem keepPrefix (m d q r s t : Nat) (h : m=q*d+r) (small : r<d)
    (tail : t<s) : q*(d*s) ≤ m*s+t ∧ m*s+t < (q+1)*(d*s) := by
  have lo := Nat.mul_le_mul_right s (show q*d ≤ m by omega)
  have hi := Nat.mul_le_mul_right s (show m+1 ≤ q*d+d by omega)
  rw [Nat.add_mul, Nat.one_mul] at hi
  rw [← Nat.mul_assoc, Nat.add_mul, Nat.one_mul]
  rw [Nat.add_mul, Nat.mul_assoc] at hi
  rw [Nat.mul_assoc] at lo
  rw [Nat.mul_assoc]
  omega

end Decimal.Constants
