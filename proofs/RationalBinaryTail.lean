import Std

namespace Decimal.RationalBinaryTail

-- The tail predictor sees the same leading and trailing bits as the
-- full predictor would see after uniform normalization.
theorem high (x k : Nat) :
    (x*2^(128+k))/2^192 = (x*2^k)/2^64 := by
  rw [Nat.add_comm 128 k, Nat.pow_add, ← Nat.mul_assoc,
      show (2:Nat)^192 = 2^64 * 2^128 by decide, Nat.mul_div_mul_right _ _ (by decide)]

-- Every accepted binary step stays within the two-word bound.
-- Factor removal preserves the gcd because the unchanged word is odd.
theorem step (x y t k : Nat) (hy : 0 < y) (lt : y < x)
    (hx : x < 2^128) (odd : Nat.gcd y 2 = 1) (hd : x-y = 2^k*t) :
    0 < t ∧ t < 2^128 ∧ y < 2^128 ∧ Nat.gcd y t = Nat.gcd x y := by
  have aux (i : Nat) : Nat.gcd y (2^i*t) = Nat.gcd y t := by
    induction i with
    | zero => simp
    | succ i ih =>
      rw [Nat.pow_succ', Nat.mul_assoc, Nat.gcd_mul_right_right_of_gcd_eq_one odd, ih]
  have nz : t ≠ 0 := by
    intro h
    rw [h, Nat.mul_zero] at hd
    omega
  have := Nat.le_mul_of_pos_left t (Nat.two_pow_pos k)
  have g := Nat.gcd_sub_self_right (Nat.le_of_lt lt)
  rw [hd,aux,Nat.gcd_comm y x] at g
  exact ⟨by omega,by omega,by omega,g⟩

-- The discarded high half of the row result is exactly zero.
theorem tail (q : Nat) (h : q < 2^128) :
    q % 2^128 = q ∧ q / 2^128 = 0 := by omega

end Decimal.RationalBinaryTail
