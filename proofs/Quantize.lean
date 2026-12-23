import Std

namespace Decimal.Quantize

-- Re-expansion by at least 77 places cannot represent a nonzero
-- rounded coefficient in any signed 256-bit storage.
theorem expansion (q k : Nat) (pos : 1 ≤ q) (gap : 77 ≤ k) :
    2^255 < q*10^k := by
  have h := Nat.mul_le_mul pos (Nat.pow_le_pow_right (by decide : 0 < 10) gap)
  exact Nat.lt_of_lt_of_le (by decide +kernel) h

-- Inexact coarsening lies strictly between adjacent integer quanta.
theorem adjacent (m q d r : Nat) (split : m=q*d+r) (lo : 0<r) (hi : r<d) :
    q*d < m ∧ m < (q+1)*d := by
  rw [Nat.add_mul,Nat.one_mul]
  omega

-- A legal finer decimal256 quantum appends at most 69 zeros.
theorem wide (digits delta : Nat) (positive : 1 ≤ digits)
    (fits : digits+delta ≤ 70) : delta ≤ 69 := by omega

end Decimal.Quantize
