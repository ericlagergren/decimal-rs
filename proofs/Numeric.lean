import Std

namespace Decimal.Numeric

-- The bounds include both signs and fit the shared signed storage.
theorem storage (p m : Nat) (hp : p ≤ 76) (h : m < 10^p) :
    m < 2^255 := by
  exact Nat.lt_trans (Nat.lt_of_lt_of_le h
    (Nat.pow_le_pow_right (by decide) hp)) (by decide +kernel)

-- Quantize first, then check precision. A one-unit increment can
-- invalidate exactly the last admissible truncated magnitude.
theorem rounded (p q : Nat) (inc : Bool) (hq : q < 10^p) :
    ¬ (q + (if inc then 1 else 0) < 10^p) ↔
      q = 10^p - 1 ∧ inc = true := by
  cases inc <;> simp <;> omega

-- Including the sign in the bound is equivalent to checking magnitude.
theorem symmetric (m p : Nat) (neg : Bool) :
    let z : Int := if neg then -(m : Int) else m
    (-(↑(10^p : Nat) : Int) < z ∧ z < ↑(10^p : Nat)) ↔ m < 10^p := by
  cases neg <;> simp <;> omega

-- Comparing at 64 bits preserves all coefficients through 18 digits.
theorem small (p m : Nat) (hp : p ≤ 18) (h : m < 10^p) :
    m < 2^63 := by
  exact Nat.lt_trans (Nat.lt_of_lt_of_le h
    (Nat.pow_le_pow_right (by decide) hp)) (by decide +kernel)

-- Checking an already rounded result against the signed 128-bit
-- magnitude bound first cannot exclude any valid compact coefficient.
theorem compact (p m : Nat) (hp : p ≤ 38) :
    (m < 2^127 ∧ m < 10^p) ↔ m < 10^p := by
  constructor
  · exact fun h => h.2
  · intro h
    exact ⟨Nat.lt_trans (Nat.lt_of_lt_of_le h
      (Nat.pow_le_pow_right (by decide) hp)) (by decide +kernel), h⟩

-- A signed remainder uses the magnitude of the unsigned remainder.
theorem remainder (p a b : Nat) (ha : a < 10^p) :
    a % b < 10^p := by
  exact Nat.lt_of_le_of_lt (Nat.mod_le a b) ha

end Decimal.Numeric
