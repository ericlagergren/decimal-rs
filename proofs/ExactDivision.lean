import Std

/- Arithmetic of finite exact division after reducing a fraction.
   The Euclidean reduction, factor extraction, resource checks and
   machine representation are separate implementation obligations. -/
namespace Decimal.ExactDivision

-- Cancel a factor coprime to the denominator.
theorem cancel (a b n : Nat) (coprime : Nat.gcd a b = 1)
    (h : b ∣ a * n) : b ∣ n := by
  have d := Nat.dvd_gcd h (Nat.dvd_mul_right b n)
  rw [Nat.gcd_mul_right, coprime, Nat.one_mul] at d
  exact d

-- A reduced fraction has a coefficient at k places precisely when
-- the denominator divides 10^k.
theorem criterion (a b k : Nat) (reduced : Nat.gcd a b = 1) :
    (∃ q, b*q = a*10^k) ↔ b ∣ 10^k := by
  constructor
  · rintro ⟨q, eq⟩
    exact cancel a b _ reduced ⟨q, eq.symm⟩
  · rintro ⟨c, eq⟩
    refine ⟨a*c, ?_⟩
    rw [eq]
    ac_rfl

-- A leftover factor coprime to ten rules out any finite expansion.
theorem repeating (a b r : Nat) (reduced : Nat.gcd a b = 1)
    (factor : r ∣ b) (large : 1 < r) (coprime : Nat.gcd 10 r = 1) :
    ¬ ∃ k q : Nat, b*q = a*10^k := by
  have none : ∀ k : Nat, ¬ r ∣ 10^k := by
    intro k
    induction k with
    | zero =>
        intro h
        rw [Nat.pow_zero] at h
        have := Nat.le_of_dvd (by decide : 0 < 1) h
        omega
    | succ k ih =>
        intro h
        rw [Nat.pow_succ, Nat.mul_comm] at h
        exact ih (cancel 10 r _ coprime h)
  rintro ⟨k, q, eq⟩
  exact none k (Nat.dvd_trans factor ((criterion a b k reduced).mp ⟨q, eq⟩))

-- Once only powers of two and five remain, the coefficient produced
-- by the shifts and multiplication reconstructs the numerator exactly.
theorem reconstruct (a t f : Nat) :
    let k := max t f
    let q := a * 2^(k-t) * 5^(k-f)
    (2^t * 5^f) * q = a * 10^k := by
  dsimp
  have ht : 2^t * 2^(max t f - t) = 2^max t f := by
    rw [← Nat.pow_add, Nat.add_sub_of_le (Nat.le_max_left t f)]
  have hf : 5^f * 5^(max t f - f) = 5^max t f := by
    rw [← Nat.pow_add, Nat.add_sub_of_le (Nat.le_max_right t f)]
  rw [show 10 = 2*5 by decide, Nat.mul_pow, ← ht, ← hf]
  ac_rfl

end Decimal.ExactDivision
