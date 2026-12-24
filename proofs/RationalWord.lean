import Std

namespace Decimal.RationalWord

-- Strip every factor of two in a single step. Both operands are odd
-- after initialization, so the smaller one b is coprime to two.
theorem strip (a b t k : Nat) (h : b ≤ a) (hb : 0 < b)
    (odd : Nat.gcd b 2 = 1) (hd : a-b = 2^k*t) :
    Nat.gcd b t = Nat.gcd b a ∧ t < a := by
  have aux (n : Nat) : Nat.gcd b (2^n*t) = Nat.gcd b t := by
    induction n with
    | zero => simp
    | succ n ih =>
      rw [Nat.pow_succ', Nat.mul_assoc, Nat.gcd_mul_right_right_of_gcd_eq_one odd, ih]
  have s := Nat.gcd_sub_self_right h
  rw [hd, aux] at s
  have : t ≤ 2^k*t := Nat.le_mul_of_pos_left t (Nat.two_pow_pos k)
  exact ⟨s, by omega⟩

-- A subtraction modulo the word radix has the same power-of-two
-- divisibility as the absolute difference for every candidate bit.
theorem wrapped (w d p : Nat) (h : d ≤ w) (hw : p ∣ w) :
    p ∣ w-d ↔ p ∣ d := by
  exact Nat.dvd_sub_iff_right h hw

theorem exactShift (n k : Nat) : n >>> k = n / (2^k) :=
  Nat.shiftRight_eq_div_pow n k

end Decimal.RationalWord
