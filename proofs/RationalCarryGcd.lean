import Std

namespace Decimal.RationalCarryGcd

-- The low-to-high quotient satisfies d*q = t + 2^w*c. A divisor of
-- d divides either summand precisely when it divides the other.
theorem carry (d q t c w : Nat) (odd : Nat.gcd d 2 = 1)
    (eq : d*q = t + 2^w*c) : Nat.gcd d t = Nat.gcd d c := by
  have aux (n : Nat) : Nat.gcd d (2^n*c) = Nat.gcd d c := by
    induction n with
    | zero => simp
    | succ n ih =>
      rw [Nat.pow_succ', Nat.mul_assoc, Nat.gcd_mul_right_right_of_gcd_eq_one odd, ih]
  rw [← aux w]
  have h : d ∣ t + 2^w*c := ⟨q, eq.symm⟩
  apply Nat.dvd_antisymm
  · have l := Nat.gcd_dvd_left d t
    exact Nat.dvd_gcd l ((Nat.dvd_add_iff_right (Nat.gcd_dvd_right d t)).mpr (Nat.dvd_trans l h))
  · have l := Nat.gcd_dvd_left d (2^w*c)
    exact Nat.dvd_gcd l ((Nat.dvd_add_iff_left (Nat.gcd_dvd_right d (2^w*c))).mpr (Nat.dvd_trans l h))

theorem ready (d q t : Nat) (hd : 0 < d)
    (eq : d*q = t + 2^512*0) : t/d = q := by
  simp only [Nat.mul_zero, Nat.add_zero] at eq
  rw [← eq, Nat.mul_div_cancel_left q hd]

-- Every odd d is its own inverse modulo 8. The Newton lifting lemma
-- in RationalCofactor doubles the number of correct bits each step.
theorem seed (d : Nat) (odd : d%2=1) : d*d%8=1 := by
  rw [Nat.mul_mod]
  have h : d%8 = 1 ∨ d%8 = 3 ∨ d%8 = 5 ∨ d%8 = 7 := by omega
  rcases h with h | h | h | h <;> rw [h] <;> decide

theorem product (a b : Nat) (ha : a < 2^256) (hb : b < 2^256) :
    a*b < 2^512 := by
  have := Nat.mul_le_mul (show a ≤ 2^256-1 by omega) (show b ≤ 2^256-1 by omega)
  omega

end Decimal.RationalCarryGcd
