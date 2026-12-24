import Std

namespace Decimal.ExactOdd

-- An inverse modulo B recovers a digit of the quotient. Here u is the
-- wrapped subtraction of the incoming carry from the current input word.
theorem inverse (u v d b : Nat) (inv : (v*d)%b = 1) :
    ((u*v)%b*d)%b = u%b := by
  rw [Nat.mod_mul_mod, Nat.mul_assoc, Nat.mul_mod u (v*d), inv, Nat.mul_one,
      Nat.mod_mod]

-- Lift the single-word equation to a prefix of arbitrary length.
-- B is the machine radix and p is B raised to the word index.
theorem liftWord (q d a carry p x digit next b : Nat)
    (heq : q*d = a+p*carry)
    (word : carry + x*d = digit+b*next) :
    (q+p*x)*d = (a+p*digit)+(p*b)*next := by
  rw [Nat.add_mul, heq, Nat.mul_assoc p, Nat.add_assoc,
      ← Nat.mul_add, word, Nat.mul_add, Nat.mul_assoc p b, Nat.add_assoc]

-- For an exact input, a candidate satisfying the prefix invariant
-- must have zero carry. Invertibility of d modulo the full radix
-- follows from oddness, but this argument only needs carry < d and
-- that the radix has no common factor with d.
theorem exact (q d a c p : Nat)
    (heq : q*d = a+p*c) (small : c < d)
    (coprime : Nat.gcd p d = 1) :
    c = 0 ↔ d ∣ a := by
  constructor
  · intro h
    subst c
    simp at heq
    exact ⟨q, by rw [← heq, Nat.mul_comm]⟩
  · intro h
    have h1 : d ∣ a + p*c := by rw [← heq]; exact Nat.dvd_mul_left d q
    have h2 : d ∣ p*c := by
      have sub := Nat.dvd_sub h1 h
      rwa [Nat.add_sub_cancel_left] at sub
    have h3 := Nat.dvd_gcd h2 (Nat.dvd_mul_right d c)
    rw [Nat.gcd_mul_right, coprime, Nat.one_mul] at h3
    by_cases h0 : c = 0
    · exact h0
    · have := Nat.le_of_dvd (by omega : 0 < c) h3
      omega

-- The high word of the product plus the incoming carry stays below d.
theorem carry (x d c b : Nat) (hx : x < b) (hc : c < d) :
    (x*d+c)/b < d := by
  rw [Nat.div_lt_iff_lt_mul (by omega : 0 < b), Nat.mul_comm d b]
  have h := Nat.mul_le_mul_right d hx
  rw [Nat.succ_mul] at h
  omega

end Decimal.ExactOdd
