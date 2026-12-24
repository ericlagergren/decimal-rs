import Std

namespace Decimal.GaussianConvergents

-- The numerator unit c is 10^256 in the workspace. The argument
-- works at any scale and includes integer truncation.
def step (c a k d : Nat) := a + k * c / (2*d)

def descend (c a : Nat) : Nat → Nat → Nat
  | 0, d => d
  | k+1, d => descend c a k (step c a (k+1) d)

theorem decreasing (c a k lo hi : Nat) (pos : 0 < lo) (h : lo ≤ hi) :
    step c a k hi ≤ step c a k lo := by
  exact Nat.add_le_add_left (Nat.div_le_div_left (by omega) (by omega)) _

-- When the two endpoints agree, every input in that interval gives
-- the same result. Each step reverses the ordering of the endpoints.
theorem collapse (c a k : Nat) (ha : 0 < a) (lo d hi : Nat)
    (pos : 0 < lo) (left : lo ≤ d) (right : d ≤ hi)
    (same : descend c a k lo = descend c a k hi) :
    descend c a k d = descend c a k lo := by
  induction k generalizing lo d hi with
  | zero =>
    simp only [descend] at same ⊢
    omega
  | succ k ih =>
    simp only [descend] at same ⊢
    rw [same]
    exact ih _ _ _ (Nat.lt_of_lt_of_le ha (Nat.le_add_right _ _))
      (decreasing c _ _ _ _ (by omega) right) (decreasing c _ _ _ _ pos left) same.symm

-- Agreement at depths k and k+1 certifies the original depth n.
-- The bound is independent of the trial-depth heuristic.
theorem certified (c a k n : Nat) (ha : 0 < a) (h : k+1 ≤ n)
    (same : descend c a k a = descend c a (k+1) a) (d : Nat) (hd : a ≤ d) :
    descend c a n d = descend c a k a := by
  induction n generalizing d with
  | zero => omega
  | succ n ih =>
    rw [descend]
    by_cases eq : n = k
    · subst n
      rw [descend] at same
      exact collapse c a k ha a _ _ ha (Nat.le_add_right _ _)
        (decreasing c _ _ _ _ ha hd) same
    · exact ih (by omega) _ (Nat.le_add_right _ _)

end Decimal.GaussianConvergents
