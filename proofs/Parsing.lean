import Std

/- Scanner model. After the significant head fills, appended digits
   contribute to the exponent and a single sticky bit. -/
namespace Decimal.Parsing

-- The invariant advances by one digit even for an arbitrarily long suffix.
theorem step (head suffix n digit : Nat) (h : suffix < 10^n) (hd : digit < 10) :
    (head * 10^n + suffix) * 10 + digit =
        head * 10^(n+1) + (suffix * 10 + digit) ∧
    suffix * 10 + digit < 10^(n+1) ∧
    (suffix * 10 + digit ≠ 0 ↔ suffix ≠ 0 ∨ digit ≠ 0) := by
  rw [Nat.pow_succ, Nat.add_mul, ← Nat.mul_assoc]
  omega

-- Cutting additional digits from the head is numerically exact iff
-- both the discarded head digits and the scanner suffix vanish.
theorem exact (q r tail n d : Nat) :
    (q * d + r) * 10^n + tail = q * (d * 10^n) ↔ r = 0 ∧ tail = 0 := by
  rw [Nat.add_mul, ← Nat.mul_assoc]
  have hp : 0 < 10^n := Nat.pow_pos (by decide)
  have hz : r * 10^n = 0 ↔ r = 0 := by rw [Nat.mul_eq_zero]; omega
  omega

end Decimal.Parsing
