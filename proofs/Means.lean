import Std

namespace Decimal.Means

-- Euclidean carry works for both signs. The remainder always fits a bin.
theorem carry (x b : Int) (hb : 0 < b) :
    x = b*(x/b) + x%b ∧ 0 ≤ x%b ∧ x%b < b := by
  exact ⟨(Int.ediv_add_emod x b).symm, Int.emod_nonneg x (by omega), Int.emod_lt_of_pos x hb⟩

-- If a retained integer prefix gives quotient q and remainder r, the
-- omitted fraction t/d cannot move q across the next integer boundary.
theorem prefix_div (q r n d t : Nat) (hr : r < n) (ht : t < d) :
    ((q*n+r)*d+t)/(n*d) = q ∧ ((q*n+r)*d+t)%(n*d) = r*d+t := by
  have h := Nat.mul_le_mul_right d (show r+1 ≤ n by omega)
  rw [Nat.add_mul, Nat.one_mul] at h
  have small : r*d+t < n*d := by omega
  have hp : 0 < n*d := by omega
  rw [Nat.add_mul, Nat.mul_assoc, Nat.add_assoc, Nat.mul_comm q]
  rw [Nat.mul_add_div hp, Nat.div_eq_of_lt small, Nat.add_zero,
      Nat.mul_add_mod, Nat.mod_eq_of_lt small]
  exact ⟨rfl,rfl⟩

-- Accumulating at most three signed contributions per element leaves
-- room for the incoming carry. Long division by a u64 count fits u128.
theorem capacity : 3*2^64*(10^18+1) < 2^127 ∧
    2^64*10^18 < 2^128 ∧ 10^198 > 2^64*10^158 := by decide +kernel

end Decimal.Means
