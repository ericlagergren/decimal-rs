import Std

namespace Decimal.TransformSquare

-- Substitution at each point, independent of the Montgomery encoding.
-- The two equal forward passes of a general product may share one value.
theorem pointwise {A R : Type} (forward : A → Nat → R)
    (mont : R → R → R) (a b : A) (same : a = b) :
    (fun i => mont (forward a i) (forward b i)) =
    (fun i => let x := forward a i; mont x x) := by
  cases same
  rfl

-- n input digits, transform length t, overhang h = 2n - t.
-- All ordered pairs for a wrapped coefficient come from the suffix.
-- This includes the central term and both orders of each mirrored pair.
theorem suffix (n t h i x y : Nat) (length : 2*n = t+h)
    (fits : h ≤ n) (index : i < h) (left : x < n) (right : y < n) :
    x+y = t+i ↔ n-h ≤ x ∧ n-h ≤ y ∧ (x-(n-h))+(y-(n-h)) = h+i := by
  omega

-- The two CRT vectors, spectrum and roots occupy 4n+2t words.
-- A shorter repair reuses the same spectrum and table prefix.
theorem workspace (n t h r : Nat) (length : 2*n = t+h)
    (width : t ≤ 4*n) (short : 2*h ≤ r) (reuse : r ≤ t)
    : 4*n+2*r ≤ 4*n+2*t ∧ 4*n+2*t ≤ 12*n ∧
    (4*n+3*t)-(4*n+2*t) = t ∧ n ≤ t := by
  omega

theorem highRead (i h r : Nat) (index : i < h) (short : 2*h ≤ r) :
    h+i < r := by
  omega

end Decimal.TransformSquare
