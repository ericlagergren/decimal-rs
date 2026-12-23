import Std

namespace Decimal.ConstTurns

-- Applying the coefficient one limb at a time preserves the residue
-- from the unbounded product, regardless of the number of limbs.
theorem step (m c limb base unit : Nat) :
    ((m*c % unit)*base + m*limb) % unit =
    (m*(c*base+limb)) % unit := by
  rw [Nat.mul_add, ← Nat.mul_assoc, Nat.add_mod, Nat.mod_mul_mod, ← Nat.add_mod]

-- With the 260-digit window both the old residue and the new term
-- fit in the same 1024-bit workspace, including the addition.
theorem space (r m d : Nat) (hr : r < 10^260) (hm : m < 10^260) (hd : d < 2^64) :
    r * 2^64 + m*d < 2^1024 := by
  have h := Nat.mul_le_mul (Nat.le_of_lt hm) (Nat.le_of_lt hd)
  omega

end Decimal.ConstTurns

namespace Decimal.ConstTurns

theorem quadrant (x u : Nat) :
    x % (u*4) / u = x / u % 4 ∧ x % (u*4) % u = x % u := by
  exact ⟨Nat.mod_mul_right_div_self x u 4, Nat.mod_mod_of_dvd x (Nat.dvd_mul_right u 4)⟩

end Decimal.ConstTurns
