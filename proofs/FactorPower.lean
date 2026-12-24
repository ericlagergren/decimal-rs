import Std

namespace Decimal.FactorPower

-- After normalization the divisor is B*d and the dividend B*m+low.
-- Restore the low word without losing either exactness or the midpoint.
theorem factor (B m low d q r : Nat) (h : m = q*d+r) (hr : r < d) (hl : low < B) :
    m*B+low = q*(d*B)+(r*B+low) ∧ r*B+low < d*B := by
  constructor
  · rw [h, Nat.add_mul, Nat.mul_assoc, Nat.add_assoc]
  · have h1 := Nat.mul_le_mul_right B hr
    rw [Nat.succ_mul] at h1
    omega

-- The top two normalized words (d,0) have the same reciprocal as
-- the one-word d. No second inverse table is required.
theorem reuse (B d : Nat) (hb : 0 < B) :
    (B^3-1)/(d*B) = (B^2-1)/d := by
  rw [Nat.mul_comm d, ← Nat.div_div_eq_div_mul]
  suffices h : (B^3-1)/B = B^2-1 by rw [h]
  have hp : 0 < B^2 := Nat.pow_pos hb
  have hq := Nat.sub_add_cancel (show 1 ≤ B^2 from hp)
  have h := congrArg (fun x => x*B) hq
  dsimp at h
  rw [Nat.add_mul, Nat.one_mul, ← Nat.pow_succ] at h
  change (B^2-1)*B + B = B^3 at h
  apply Nat.le_antisymm
  · apply Nat.lt_succ_iff.mp
    rw [Nat.div_lt_iff_lt_mul hb, Nat.succ_eq_add_one, Nat.add_mul, Nat.one_mul]
    omega
  · rw [Nat.le_div_iff_mul_le hb]
    omega

-- Exact ranges in which the factorization removes a limb.
theorem boundaries :
    10^19 < 2^64 ∧ 2^64 ≤ 10^20 ∧ 5^27 < 2^64 ∧ 2^64 ≤ 5^28 ∧
    10^38 < 2^128 ∧ 2^128 ≤ 10^39 ∧ 5^55 < 2^128 ∧ 2^128 ≤ 5^56 ∧
    10^57 < 2^192 ∧ 2^192 ≤ 10^58 ∧ 5^77 < 2^192 := by decide +kernel

end Decimal.FactorPower
