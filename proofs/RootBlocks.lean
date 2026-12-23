import Std

namespace Decimal.RootBlocks

-- Truncated division still bounds any valid next digit from above.
theorem estimate (n t u d : Nat) (hu : 0 < u) (ht : 0 < t / u)
    (fits : (t+d)*d ≤ n) : d ≤ (n/u)/(t/u) := by
  apply (Nat.le_div_iff_mul_le ht).mpr
  apply (Nat.le_div_iff_mul_le hu).mpr
  rw [Nat.mul_assoc]
  have h := Nat.mul_le_mul_left d (Nat.div_mul_le_self t u)
  rw [Nat.mul_comm d t] at h
  exact Nat.le_trans h (Nat.le_trans (Nat.mul_le_mul_right d (Nat.le_add_right t d)) fits)

-- After correction, the chosen digit and remainder reconstruct the input.
theorem step (p n d : Nat) (h : (2*p+d)*d ≤ n) :
    (p+d)*(p+d) + (n-(2*p+d)*d) = p*p+n := by
  have e : (p+d)*(p+d) = p*p+(2*p+d)*d := by
    rw [Nat.add_mul, Nat.mul_add, Nat.mul_add, Nat.add_mul, Nat.two_mul,
        Nat.add_mul, Nat.mul_comm d p]
    omega
  rw [e, Nat.add_assoc, Nat.add_sub_of_le h]

-- Maximality of the digit gives the strict bound needed at the next step.
theorem remainder (p n d : Nat) (h : n < (2*p+(d+1))*(d+1)) :
    n-(2*p+d)*d < 2*(p+d)+1 := by
  rw [Nat.mul_add, Nat.mul_one, ← Nat.add_assoc (2*p) d 1,
      Nat.add_mul (2*p+d) 1 d, Nat.one_mul] at h
  omega

-- The radix itself fails the trial test, even when the estimate saturates.
theorem cap (q r b x : Nat) (hr : r ≤ 2*q) (hx : x < b*b) :
    r*(b*b)+x < (2*(q*b)+b)*b := by
  rw [Nat.add_mul, ← Nat.mul_assoc 2 q b, Nat.mul_assoc (2*q) b b]
  exact Nat.add_lt_add_of_le_of_lt (Nat.mul_le_mul_right _ hr) hx

theorem capacity : 10^156 ≤ (10^18)^9 ∧
    (2*10^78 + 10^9)*10^9 < 2^512 ∧ (10^9+1)*2^63 < 2^128 := by
  decide +kernel

end Decimal.RootBlocks
