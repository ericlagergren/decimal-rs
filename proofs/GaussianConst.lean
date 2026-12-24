import Std

namespace Decimal.GaussianConst

-- n = k * ONE^2. All the integer denominators are at least a.
def step (a n d : Nat) := a + n / (2*d)

theorem lower (a n d : Nat) : a ≤ step a n d := by
  exact Nat.le_add_right a (n / (2*d))

theorem reverseStep (a n x y : Nat) (hx : 0 < x) (xy : x ≤ y) :
    step a n y ≤ step a n x := by
  unfold step
  apply Nat.add_le_add_left
  apply (Nat.le_div_iff_mul_le (show 0 < 2*x by omega)).mpr
  exact Nat.le_trans (Nat.mul_le_mul_left (n / (2*y)) (show 2*x ≤ 2*y by omega))
    (Nat.div_mul_le_self n (2*y))

-- Remaining numerators in descending order, from level k-1 to 1.
def run (a : Nat) : List Nat → Nat → Nat
  | [], d => d
  | n :: ns, d => run a ns (step a n d)

-- The order reverses at every step. Equality of the two outside
-- evaluations forces equality of every intermediate evaluation.
theorem squeeze (a : Nat) (pos : 0 < a) (ns : List Nat)
    (x y z : Nat) (hx : 0 < x) (xy : x ≤ y) (yz : y ≤ z)
    (same : run a ns x = run a ns z) : run a ns y = run a ns x := by
  induction ns generalizing x y z with
  | nil =>
    simp only [run] at same ⊢
    omega
  | cons n ns ih =>
    simp only [run] at same ⊢
    have h := ih (step a n z) (step a n y) (step a n x)
      (Nat.lt_of_lt_of_le pos (lower a n z)) (reverseStep a n y z (by omega) yz)
      (reverseStep a n x y hx xy) same.symm
    exact h.trans same.symm

-- Adjacent depths start the common suffix at a and step a n a.
-- A full tail starts that suffix at step a n d for some d ≥ a.
theorem certified (a n d : Nat) (ns : List Nat) (pos : 0 < a) (tail : a ≤ d)
    (matchPair : run a ns a = run a ns (step a n a)) :
    run a ns (step a n d) = run a ns a :=
  squeeze a pos ns a (step a n d) (step a n a) pos (lower a n d)
    (reverseStep a n a d pos tail) matchPair

end Decimal.GaussianConst
