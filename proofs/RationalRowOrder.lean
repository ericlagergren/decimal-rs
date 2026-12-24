import Std

namespace Decimal.RationalRowOrder

-- Both orientations of the first nontrivial row have nonzero entries.
-- Subtracting rows with opposite signs preserves the sign separation.
theorem signs (a b c d k : Int) (ha : 0 < a) (hb : b ≤ 0)
    (hc : c ≤ 0) (hd : 0 < d) (hk : 0 < k) :
    0 < a-c ∧ b-d < 0 ∧ c-a < 0 ∧ 0 < d-b ∧
    0 < k*a ∧ k*b ≤ 0 ∧ k*c ≤ 0 ∧ 0 < k*d := by
  exact ⟨by omega, by omega, by omega, by omega,
    Int.mul_pos hk ha, Int.mul_nonpos_of_nonneg_of_nonpos (by omega) hb,
    Int.mul_nonpos_of_nonneg_of_nonpos (by omega) hc, Int.mul_pos hk hd⟩

-- Exchanging packed rows before application preserves the GCD of
-- the two exact shifted outputs.
theorem exchange (x y a b c d n : Nat) :
    Nat.gcd ((d*y-c*x)/2^n) ((a*x-b*y)/2^n) =
    Nat.gcd ((a*x-b*y)/2^n) ((d*y-c*x)/2^n) := Nat.gcd_comm _ _

-- A shift below 64 needs only the low pair of words. Higher words
-- disappear upon taking the low 64 bits of the quotient.
theorem adjacent (hi lo n : Nat) (hn : n ≤ 30) :
    ((lo + 2^128*hi) / 2^n) % 2^64 = (lo / 2^n) % 2^64 := by
  have he : 2^128*hi = 2^n*(2^64*(2^(64-n)*hi)) := by
    rw [← Nat.mul_assoc, ← Nat.mul_assoc, ← Nat.pow_add, ← Nat.pow_add]
    have e : n+64+(64-n) = 128 := by omega
    rw [e]
  rw [he, Nat.add_mul_div_left _ _ (Nat.two_pow_pos _), Nat.add_mul_mod_self_left]

end Decimal.RationalRowOrder
