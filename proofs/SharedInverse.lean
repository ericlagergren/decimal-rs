import Std

namespace Decimal.SharedInverse

-- The backward copy starts with h+2 seed words. The last write is
-- at n+1 and each destination is strictly above its source.
theorem refinement (n h i : Nat) (recurses : 24 < n)
    (width : h = (n+1)/2+2) (index : i < h+2) :
    h < n ∧ h+2 ≤ n ∧ n+4 ≤ 2*h ∧ i < n-h+i ∧ n-h+i < n+2 ∧
    2*(2*n+2) + 16*n ≤ 20*n+4 ∧ 2*n+3 + 16*n ≤ 20*n+4 := by
  omega

-- After the high-product bound proved in coeff_inverse.py and
-- radix_large.py, zero, one or two iterations restore the invariant.
def adjust (r d : Nat) := if r < d then 0 else if r-d < d then 1 else 2

theorem correction (r d : Nat) (bound : r < 3*d) :
    adjust r d ≤ 2 ∧ adjust r d*d ≤ r ∧ r-adjust r d*d < d ∧
    r = adjust r d*d + (r-adjust r d*d) := by
  unfold adjust
  split
  · omega
  · split <;> omega

-- In either base the corrected quotient still fits the same n words.
theorem window (a q r d c : Nat) (small : a < c*d)
    (estimate : a = q*d+r) (bound : r < 3*d) :
    q+adjust r d < c ∧ a = (q+adjust r d)*d + (r-adjust r d*d) := by
  have h := correction r d bound
  have eq : a = (q+adjust r d)*d + (r-adjust r d*d) := by
    rw [Nat.add_mul]
    omega
  refine ⟨?_, eq⟩
  exact Nat.lt_of_mul_lt_mul_right (show (q+adjust r d)*d < c*d by omega)

end Decimal.SharedInverse
