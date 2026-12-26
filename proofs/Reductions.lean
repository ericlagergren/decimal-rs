import Std

/- Capacity of the signed decimal bins in crates/numkit/src/interchange/reductions.rs.
   Bound the sum of absolute values, independently of signs or merge order. -/
namespace Decimal.Reductions

theorem capacity (terms digits bins : Nat)
    (h : terms < 2^64) (room : digits + 20 ≤ 18*bins) :
    terms * 10^digits < (10^18)^bins := by
  have count : terms < 10^20 := by omega
  rw [← Nat.pow_mul]
  calc
    terms * 10^digits < 10^20 * 10^digits := Nat.mul_lt_mul_of_pos_right count (by exact Nat.pow_pos (by decide))
    _ = 10^(digits + 20) := by rw [← Nat.pow_add, Nat.add_comm 20 digits]
    _ ≤ 10^(18*bins) := Nat.pow_le_pow_right (by decide) room

-- An input occupies at most Emax - Etiny + 1 decimal digits. A fixed
-- input uses only the signed magnitude digits. Products double the span.
def enough (digits sums dots : Nat) : Prop :=
  digits + 20 ≤ 18*sums ∧ 2*digits + 20 ≤ 18*dots

theorem storage :
    enough (96+101+1) 13 24 ∧ enough (384+398+1) 45 89 ∧
    enough (6144+6176+1) 686 1371 ∧
    enough 10 2 3 ∧ enough 19 3 4 ∧ enough 29 3 5 ∧
    enough 39 4 6 ∧ enough 77 6 10 := by
  unfold enough
  decide

-- The sign of the highest nonzero signed bin dominates all lower bins.
theorem leading (scale : Nat) (digit tail : Int)
    (ht : -(scale:Int) < tail ∧ tail < scale) (hd : digit ≠ 0) :
    (digit * scale + tail < 0 ↔ digit < 0) := by
  by_cases neg : digit < 0
  · have h := Int.mul_le_mul_of_nonneg_right (show digit ≤ -1 by omega) (show (0:Int) ≤ scale by omega)
    rw [Int.neg_one_mul] at h
    omega
  · have h := Int.mul_le_mul_of_nonneg_right (show 1 ≤ digit by omega) (show (0:Int) ≤ scale by omega)
    rw [Int.one_mul] at h
    omega

-- The six leading normalized bins fit in U512, with room for a
-- guard digit even when only one digit of the highest bin is occupied.
theorem guard : 10^78 ≤ (10^18)^5 ∧ (10^18)^6 < 2^512 := by decide +kernel

end Decimal.Reductions
