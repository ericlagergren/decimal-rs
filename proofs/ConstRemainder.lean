import Std

namespace Decimal.ConstRemainder

-- After aligning at the preferred exponent, the exact integer residue
-- fits the format. The coefficient which was not shifted bounds it.
theorem fits (a b limit : Nat) (pos : 0 < b)
    (unaligned : a < limit ∨ b < limit) :
    a % b < limit ∧ a % b + b * (a / b) = a := by
  have eq := Nat.mod_add_div a b
  have lt := Nat.mod_lt a pos
  exact ⟨by omega, eq⟩

-- When the divisor was shifted beyond the dividend, return the
-- original coefficient at its existing exponent.
theorem smaller (a b : Nat) (h : a < b) : a % b = a :=
  Nat.mod_eq_of_lt h

-- Lifting to any common finer quantum preserves the division identity.
-- The sign of a zero residue is retained separately by the caller.
theorem scaled (a b scale : Nat) (pos : 0 < b) (s : 0 < scale) :
    a * scale = (a % b) * scale + (b * scale) * (a / b) ∧
    (a % b) * scale < b * scale := by
  have h := congrArg (fun v => v * scale) (Nat.mod_add_div a b)
  change (a % b + b * (a / b)) * scale = a * scale at h
  rw [Nat.add_mul, Nat.mul_right_comm b] at h
  exact ⟨h.symm, Nat.mul_lt_mul_of_pos_right (Nat.mod_lt a pos) s⟩

end Decimal.ConstRemainder
