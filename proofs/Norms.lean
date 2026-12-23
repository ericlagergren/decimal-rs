import Std

namespace Decimal.Norms

-- Bringing down a pair of digits and subtracting the trial product
-- preserves the decomposition into square and remainder.
theorem step (q r p d : Nat) (h : (20*q+d)*d ≤ 100*r+p) :
    (10*q+d)*(10*q+d) + (100*r+p-(20*q+d)*d) = 100*(q*q+r)+p := by
  have eq : (10*q+d)*(10*q+d) = 100*(q*q)+(20*q+d)*d := by
    rw [Nat.add_mul, Nat.mul_add, Nat.mul_add, Nat.add_mul]
    have u : 10*q*(10*q) = 100*(q*q) := by
      rw [show (100 : Nat) = 10*10 by decide]
      ac_rfl
    have v : 20*q*d = 10*q*d + d*(10*q) := by
      rw [show (20 : Nat) = 10+10 by decide, Nat.add_mul, Nat.add_mul, Nat.mul_comm d]
    omega
  rw [eq, Nat.mul_add 100 (q*q) r]
  omega

-- Maximality of the selected digit bounds the new remainder strictly
-- below the next odd number. Hence the new root is the floor root.
theorem bound (q r p d : Nat) (h : 100*r+p < (20*q+(d+1))*(d+1)) :
    100*r+p-(20*q+d)*d < 2*(10*q+d)+1 := by
  rw [Nat.mul_add, Nat.mul_one, ← Nat.add_assoc (20*q) d 1, Nat.add_mul (20*q+d) 1 d, Nat.one_mul] at h
  omega

-- A positive fractional tail smaller than one unit cannot cross the
-- next integer square, even if the retained part is itself a square.
theorem sticky (n q d t : Nat) (ht : t < d) (lo : q*q ≤ n)
    (hi : n < (q+1)*(q+1)) :
    q*q*d ≤ n*d+t ∧ n*d+t < (q+1)*(q+1)*d := by
  have a := Nat.mul_le_mul_right d lo
  have b := Nat.mul_le_mul_right d (show n+1 ≤ (q+1)*(q+1) by omega)
  rw [Nat.add_mul, Nat.one_mul] at b
  omega

theorem capacity : (10^81)^2 ≤ 10^162 ∧ (10^90)^2 = 10^180 ∧
    1000*10^90 < 2^512 := by decide +kernel

end Decimal.Norms
