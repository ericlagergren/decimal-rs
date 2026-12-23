import Std

/- Link the quarter-unit representatives in the Fixed256 Kani harness
   to arbitrary exact rational tails. These proofs only need integer
   addition, a common denominator, and a correct classification at input. -/
namespace Decimal.Fused

def quarter (r d : Int) : Int :=
  if r = 0 then 0 else if 2*r < d then 1 else if 2*r = d then 2 else 3

-- Orient both sides by the input sign. Let delta be the difference
-- of their signed integer parts. The output fraction contributes with
-- the opposite sign precisely when the sign changed during cancellation.
theorem lift_quarters (delta r d witness : Int) (flip : Bool)
    (hr : 0 ≤ r) (hd : r < d) (hw : 0 ≤ witness) (hu : witness < 4)
    (eq : 4*delta + quarter r d = if flip then -witness else witness) :
    ∃ t : Int, 0 ≤ t ∧ t < d ∧ (t = 0 ↔ r = 0) ∧
       quarter t d = witness ∧ delta*d + r = if flip then -t else t := by
  have hq : 0 ≤ quarter r d ∧ quarter r d < 4 := by
    unfold quarter
    omega
  cases flip
  · simp only [Bool.false_eq_true, ↓reduceIte] at eq ⊢
    have hz : delta = 0 := by omega
    exact ⟨r, hr, hd, Iff.rfl, by omega, by simp [hz]⟩
  · simp only [↓reduceIte] at eq ⊢
    by_cases zero : r = 0
    · have qz : quarter r d = 0 := by simp [quarter, zero]
      have hz : delta = 0 := by omega
      exact ⟨r, hr, hd, Iff.rfl, by omega, by simp [hz, zero]⟩
    · have positive : 0 < quarter r d := by
        unfold quarter
        omega
      have hb : delta = -1 := by omega
      refine ⟨d-r, by omega, by omega, by omega, ?_, ?_⟩
      · unfold quarter at eq ⊢
        omega
      · simp only [hb, Int.neg_one_mul]
        omega

-- The overflow branch also transfers. Neither tail can move the sum
-- across an integral threshold in the chosen orientation.
theorem overflow (a bound r d : Int) (hr : 0 ≤ r) (hd : r < d)
    (outside : 4*a + quarter r d ≥ 4*bound ∨ 4*a + quarter r d ≤ -(4*bound)) :
    a*d+r ≥ bound*d ∨ a*d+r ≤ -(bound*d) := by
  have pos : 0 < d := by omega
  rcases outside with ge | le
  · have h : bound ≤ a := by
      unfold quarter at ge
      omega
    have := Int.mul_le_mul_of_nonneg_right h (by omega : 0 ≤ d)
    omega
  · by_cases zero : r = 0
    · simp [quarter, zero] at le
      have := Int.mul_le_mul_of_nonneg_right (by omega : a ≤ -bound) (by omega : 0 ≤ d)
      rw [Int.neg_mul] at this
      omega
    · have h : a+1 ≤ -bound := by
        unfold quarter at le
        omega
      have := Int.mul_le_mul_of_nonneg_right h (by omega : 0 ≤ d)
      rw [Int.neg_mul, Int.add_mul, Int.one_mul] at this
      omega

-- In Fixed256::finish, a nonzero product shifted left by more than
-- 77 decimal positions cannot be rescued by any signed addend, even
-- the magnitude 2^255. The same bound covers overflow of the U512 shift.
theorem early_rejection (m k b : Nat) (hm : 0 < m) (hb : b ≤ 2^255)
    (rejected : 77 < k ∨ 2^512 ≤ m*10^k) :
    2^255 < m*10^k - b := by
  have big : 2^256 < m*10^k := by
    rcases rejected with large | wide
    · calc
        2^256 < 1*10^78 := by decide +kernel
        _ ≤ m*10^k := Nat.mul_le_mul hm (Nat.pow_le_pow_right (by decide) large)
    · omega
  omega

end Decimal.Fused
