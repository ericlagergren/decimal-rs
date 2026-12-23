import Std

namespace Decimal.ConstOperand

-- The low diagnostic digits survive conversion exactly, including
-- leading zeros of the discarded block. No rounding carry is possible.
theorem diagnostic (m n : Nat) :
    m - m / 10^n * 10^n = m % 10^n ∧ m % 10^n < 10^n := by
  have h := Nat.div_add_mod m (10^n)
  rw [Nat.mul_comm (m / 10^n)]
  exact ⟨by omega, Nat.mod_lt _ (Nat.pow_pos (by decide))⟩

-- The largest signed magnitude, all IEEE coefficients and all payloads
-- fit the unpacked carrier before the destination rounds.
theorem capacity (m : Nat) (h : m ≤ 2^255 ∨ m < 10^70) : m < 2^256 := by
  omega

end Decimal.ConstOperand
