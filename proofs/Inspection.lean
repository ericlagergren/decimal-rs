import Std

namespace Decimal.Inspection

-- Removing all t trailing zeros shifts the exponent and preserves the
-- upper precision bound. The lower bound expresses integrality.
theorem fit (digits t e scale p : Int) :
    (e + scale ≥ -t ∧ digits + (e + scale) ≤ p) ↔
    (0 ≤ e + t + scale ∧ (digits - t) + (e + t + scale) ≤ p) := by omega

-- Each digit extraction consumes exactly one radix-ten digit.
theorem extract (n : Nat) : n = n / 10 * 10 + n % 10 ∧ n % 10 < 10 := by omega

-- A block fits one limb and every bounded coefficient fits the iterator.
theorem capacity : 10^19 < 2^64 ∧ 2^255 < 10^77 := by decide +kernel

end Decimal.Inspection
