import Std

namespace Decimal.RationalHalf

def Same (a b x y : Int) : Prop :=
  ∀ k : Int, (k ∣ a ∧ k ∣ b) ↔ (k ∣ x ∧ k ∣ y)

theorem step (a b q : Int) : Same a b b (a-q*b) := by
  intro k
  have mul (h : k ∣ b) : k ∣ q*b := by
    obtain ⟨z, hz⟩ := h
    exact ⟨q*z, by rw [hz, ← Int.mul_assoc, Int.mul_comm q k, Int.mul_assoc]⟩
  constructor
  · exact fun ⟨ha,hb⟩ => ⟨hb, Int.dvd_sub ha (mul hb)⟩
  · intro ⟨hb,hr⟩
    have h := Int.dvd_add hr (mul hb)
    rw [Int.sub_add_cancel] at h
    exact ⟨h,hb⟩

-- The two recursive transforms may use approximate leading parts.
-- Only the full-operand action of their row operations matters.
theorem bridge {a b c d u v q : Int} (r : Same a b c d)
    (s : Same d (c-q*d) u v) : Same a b u v :=
  fun k => (r k).trans ((step c d q k).trans (s k))

theorem magnitudes {a b u v : Int} (h : Same a b u v) :
    a.natAbs.gcd b.natAbs = u.natAbs.gcd v.natAbs := by
  have eq (k : Nat) : k ∣ a.natAbs.gcd b.natAbs ↔ k ∣ u.natAbs.gcd v.natAbs := by
    have t := h k
    simp only [← Int.natAbs_dvd_natAbs, Int.natAbs_ofNat] at t
    rw [Nat.dvd_gcd_iff, Nat.dvd_gcd_iff]
    exact t
  exact Nat.dvd_antisymm ((eq _).mp (Nat.dvd_refl _)) ((eq _).mpr (Nat.dvd_refl _))

end Decimal.RationalHalf
