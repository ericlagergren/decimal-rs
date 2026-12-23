import Std

namespace Decimal.RepresentationOrder

-- Equal leading positions bound the alignment gap by the difference
-- in digit counts. Even the full 77-digit case fits in four limbs.
theorem alignment (i j d x : Nat) (hu : x < 10^(i+1))
    (he : i+d = j) (hj : j ≤ 76) :
    d ≤ 76 ∧ x * 10^d < 2^256 := by
  constructor
  · omega
  calc
    x * 10^d < 10^(i+1) * 10^d :=
      Nat.mul_lt_mul_of_pos_right hu (Nat.pow_pos (by decide))
    _ = 10^(j+1) := by rw [← Nat.pow_add, show i+1+d = j+1 by omega]
    _ ≤ 10^77 := Nat.pow_le_pow_right (by decide) (by omega)
    _ < 2^256 := by decide

-- One step down through a power of ten selects the maximum significand
-- of the finer band, exactly one unit below the rescaled source.
theorem predecessor (p : Nat) : 10^(p+1) - 1 + 1 = 10^p * 10 := by
  have h : 0 < 10^(p+1) := Nat.pow_pos (by decide)
  rw [Nat.sub_add_cancel h, Nat.pow_succ]

end Decimal.RepresentationOrder
