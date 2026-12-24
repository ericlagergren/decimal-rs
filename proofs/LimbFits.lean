import Std

namespace Decimal.LimbFits

-- The high-half test used before dividing a two-block product.
theorem room (hi lo base d : Nat) (hl : lo < base) (hd : 0 < d) :
    (hi * base + lo) / d < base ↔ hi < d := by
  rw [Nat.div_lt_iff_lt_mul hd, Nat.mul_comm base d]
  constructor
  · intro h
    exact Nat.lt_of_not_ge fun hn => by
      have := Nat.mul_le_mul_right base hn
      omega
  · intro h
    have bound := Nat.mul_le_mul_right base h
    rw [Nat.succ_mul] at bound
    omega

-- One more quotient word preserves the Euclidean invariant. The digit
-- routine supplies a reduced remainder and a decomposition.
theorem extend (n q r d b x y z : Nat)
    (h : n = q*d+r) (hr : r < d) (hx : x < b)
    (step : r*b+x = y*d+z) (hz : z < d) :
    n*b+x = (q*b+y)*d+z ∧ y < b ∧ z < d := by
  constructor
  · rw [h, Nat.add_mul, Nat.mul_right_comm q, Nat.add_assoc, step,
        Nat.add_mul, Nat.add_assoc]
  · refine ⟨?_, hz⟩
    apply Nat.lt_of_not_ge
    intro bad
    have h₁ := Nat.mul_le_mul_right b hr
    rw [Nat.succ_mul, Nat.mul_comm d b] at h₁
    have h₂ := Nat.mul_le_mul_right d bad
    omega

-- A shifted remainder and divisor give the original midpoint test.
theorem normalized (r d s : Nat) (hs : s > 0) :
    (r*s = 0 ↔ r = 0) ∧
    (2*(r*s) < d*s ↔ 2*r < d) ∧
    (2*(r*s) = d*s ↔ 2*r = d) := by
  rw [← Nat.mul_assoc, Nat.mul_lt_mul_right hs, Nat.mul_right_cancel_iff hs]
  rw [Nat.mul_eq_zero]
  omega

-- A carry while doubling is strictly above the midpoint.
theorem side (r d b : Nat) (hd : d < b) :
    (2*r < b ∧ (2*r)%b < d ↔ 2*r < d) ∧
    (2*r < b ∧ (2*r)%b = d ↔ 2*r = d) := by
  by_cases h : 2*r < b
  · simp [h, Nat.mod_eq_of_lt h]
  · omega

-- The high part determines the least decimal cut before rounding.
-- Adjacent powers bound it on both sides, for any coefficient width.
theorem fit (m limit k : Nat) (hl : 0 < limit)
    (lo : 10^k ≤ m / limit) (hi : m / limit < 10^(k+1)) :
    limit ≤ m / 10^k ∧ m / 10^(k+1) < limit := by
  rw [Nat.le_div_iff_mul_le (by omega : 0 < limit)] at lo
  rw [Nat.div_lt_iff_lt_mul hl] at hi
  rw [Nat.le_div_iff_mul_le (Nat.pow_pos (by decide : 0 < 10)), Nat.div_lt_iff_lt_mul (Nat.pow_pos (by decide : 0 < 10)),
      Nat.mul_comm limit, Nat.mul_comm limit]
  exact ⟨lo, hi⟩

-- A signed destination has one extra magnitude. Precisely this interval
-- can truncate to MIN at the next finer scale.
theorem signedEdge (m limit d : Nat) (hd : d > 0) :
    m / d = limit ↔ limit*d ≤ m ∧ m-limit*d < d := by
  have h := Nat.le_div_iff_mul_le hd (x := limit) (y := m)
  have g := Nat.div_lt_iff_lt_mul hd (x := m) (y := limit+1)
  rw [Nat.add_mul, Nat.one_mul] at g
  omega

end Decimal.LimbFits
