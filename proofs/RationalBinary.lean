import Std

namespace Decimal.RationalBinary

-- Extract the common power of two and restore it after reduction.
theorem restore (a b k : Nat) :
    Nat.gcd (2^k*a) (2^k*b) = 2^k*Nat.gcd a b :=
  Nat.gcd_mul_left _ _ _

-- Odd b is coprime to two. Each stripped factor after subtraction
-- preserves the gcd, with the next difference strictly smaller.
theorem step (a b t : Nat) (hb : 0 < b) (h : b ≤ a)
    (odd : Nat.gcd b 2 = 1) (ht : a-b = 2*t) :
    Nat.gcd b t = Nat.gcd b a ∧ t < a := by
  have s := Nat.gcd_sub_self_right h
  rw [ht, Nat.gcd_mul_right_right_of_gcd_eq_one odd] at s
  exact ⟨s, by omega⟩

theorem equalFactors (a : Nat) (ha : 0 < a) :
    a / Nat.gcd a a = 1 := by rw [Nat.gcd_self, Nat.div_self ha]

end Decimal.RationalBinary
