import Std

namespace Decimal.RationalSkew

-- The mixed-width remainder fits a word. Since b is odd, all powers
-- of two in the remainder can be removed before the word loop.
theorem finish (a b t k : Nat) (hb : 0 < b) (small : b < 2^64)
    (odd : Nat.gcd b 2 = 1) (hr : a % b = 2^k * t) :
    Nat.gcd b t = Nat.gcd a b ∧ t < 2^64 := by
  have aux (i : Nat) : Nat.gcd b (2^i*t) = Nat.gcd b t := by
    induction i with
    | zero => simp
    | succ i ih =>
      rw [Nat.pow_succ', Nat.mul_assoc, Nat.gcd_mul_right_right_of_gcd_eq_one odd, ih]
  have h : Nat.gcd b (a%b) = Nat.gcd a b := by
    rw [Nat.gcd_comm b, ← Nat.gcd_rec, Nat.gcd_comm b]
  rw [hr, aux] at h
  have := Nat.mod_lt a hb
  have : t ≤ 2^k*t := Nat.le_mul_of_pos_left t (Nat.two_pow_pos k)
  exact ⟨h, by omega⟩

end Decimal.RationalSkew
