import Std
namespace Decimal.Roots

-- A one-sided enclosure separated from zero certifies the exact sign.
theorem sign (l y h : Int) (a : l ≤ y) (b : y ≤ h) :
    (h < 0 → y < 0) ∧ (0 < l → 0 < y) ∧ (l = 0 → h = 0 → y = 0) := by omega

-- With certified signs, replacing the matching endpoint preserves the
-- sign change and shrinks the interval. This is the discrete invariant,
-- independent of the intermediate value theorem for real polynomials.
theorem shrink (l m h a b c : Int) (lt : l < m) (gt : m < h)
    (opposite : (a < 0) ≠ (c < 0)) :
    if (a < 0) = (b < 0) then (b < 0) ≠ (c < 0) ∧ h-m < h-l
    else (a < 0) ≠ (b < 0) ∧ m-l < h-l := by
  split
  · next he => exact ⟨he ▸ opposite, by omega⟩
  · next he => exact ⟨he, by omega⟩
end Decimal.Roots
