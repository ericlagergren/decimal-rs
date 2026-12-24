import Std

namespace Decimal.RuntimeCompare

-- If scaling a signed word by a positive factor overflows, its sign
-- determines the order relative to every representable peer.
theorem beyond (x y factor bound : Int) (hf : 0 < factor)
    (hy : -bound ≤ y ∧ y < bound)
    (h : x*factor < -bound ∨ bound ≤ x*factor) :
    (x*factor < y ↔ x < 0) ∧ (y < x*factor ↔ x > 0) := by
  have hn : x < 0 → x*factor < 0 := by
    intro hx
    simpa using Int.mul_lt_mul_of_pos_right hx hf
  have hp : 0 ≤ x → 0 ≤ x*factor := fun hx => Int.mul_nonneg hx (by omega)
  have hz : x = 0 → x*factor = 0 := by intro hx; simp [hx]
  omega

end Decimal.RuntimeCompare
