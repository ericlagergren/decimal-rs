import Std

namespace Decimal.CubeRoot

-- Trial increment after appending a digit to the shifted prefix p.
theorem identity (p d : Nat) :
    (p+d)^3 = p^3 + (3*p*p + 3*p*d + d*d)*d := by
  rw [show (3:Nat)*p*p=(p+p+p)*p by rw [show (3:Nat)*p=p+p+p by omega], show (3:Nat)*p*d=(p+p+p)*d by rw [show (3:Nat)*p=p+p+p by omega]]
  simp only [Nat.pow_succ, Nat.pow_zero, Nat.one_mul, Nat.mul_one, Nat.mul_add, Nat.add_mul,
    Nat.mul_assoc, Nat.mul_left_comm, Nat.mul_comm]
  omega

theorem step (p n d : Nat) (fits : (3*p*p+3*p*d+d*d)*d ≤ n) :
    (p+d)^3 + (n-(3*p*p+3*p*d+d*d)*d) = p^3+n := by
  rw [identity, Nat.add_assoc, Nat.add_sub_of_le fits]

theorem upper (p n d : Nat) (fits : (3*p*p+3*p*d+d*d)*d ≤ n) :
    3*p*p*d ≤ n := by
  exact Nat.le_trans (Nat.mul_le_mul_right _ (by omega)) fits

theorem capacity : 10^234 = (10^18)^13 ∧ 10^72 < 2^256 ∧
    10^144 < 2^512 ∧ 10^163 < 2^576 ∧ (10^12)^3 < 2^128 := by
  decide +kernel

end Decimal.CubeRoot
