import Std

namespace Decimal.RationalGuardedStep

-- Subtracting the guard before division chooses the largest safe step.
theorem guard (u v : Nat) (hu : 2^63 ≤ u) (hv : 0 < v) :
    let q := (u-2^63)/v
    q*v + 2^63 ≤ u ∧ u < (q+1)*v + 2^63 := by
  have := Nat.div_mul_le_self (u-2^63) v
  have := Nat.mod_lt (u-2^63) hv
  have := Nat.mod_add_div (u-2^63) v
  rw [Nat.mul_comm v] at this
  dsimp only
  rw [Nat.add_mul, Nat.one_mul]
  omega

-- Dropping 32 low bits gives an upper estimate. Its product fits
-- in 128 bits and, even if high, overshoots by less than one divisor.
theorem estimate (l v : Nat) (hl : l < 2^96) (hv : 2^64 ≤ v) :
    let q := (l/2^32)/(v/2^32)
    q < 2^32 ∧ q*v < 2^128 ∧ q*v < l+v ∧ l < (q+1)*v := by
  let q := (l/2^32)/(v/2^32)
  have h : 0 < v/2^32 := by omega
  have small : q < 2^32 := by
    apply (Nat.div_lt_iff_lt_mul h).mpr
    omega
  have low : q*(v/2^32) ≤ l/2^32 := Nat.div_mul_le_self _ _
  have high : l/2^32 < (q+1)*(v/2^32) := (Nat.div_lt_iff_lt_mul h).mp (Nat.lt_succ_self q)
  have lower := Nat.mul_le_mul_left (q+1) (Nat.mul_div_le v (2^32))
  rw [Nat.mul_left_comm (q+1)] at lower
  have upper := Nat.mul_le_mul_left q (show v ≤ 2^32*(v/2^32)+(2^32-1) by omega)
  rw [Nat.mul_add, Nat.mul_left_comm q] at upper
  change q < 2^32 ∧ q*v < 2^128 ∧ q*v < l+v ∧ l < (q+1)*v
  omega

theorem correct (l v q : Nat) (_hv : 0 < v) (h₁ : q*v < l+v) (h₂ : l < (q+1)*v) :
    (if q*v > l then q-1 else q) = l/v := by
  split
  · have pos : q ≠ 0 := by intro h; subst q; simp_all
    have eq : q-1+1 = q := by omega
    symm
    apply Nat.div_eq_of_lt_le
    · rw [Nat.sub_mul, Nat.one_mul]
      omega
    · rw [eq]
      omega
  · symm
    apply Nat.div_eq_of_lt_le
    · omega
    · omega

end Decimal.RationalGuardedStep
