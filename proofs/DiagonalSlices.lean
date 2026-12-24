import Std

namespace Decimal.DiagonalSlices

-- Every nonempty column has a nonempty contiguous interval inside both
-- factors, even if one factor is much shorter than the other.
theorem ranges (a b k : Nat) (ha : 0 < a) (hb : 0 < b)
    (hk : k < a+b-1) :
    let start := k+1-b
    let stop := min (k+1) a
    let n := stop-start
    let right := k+1-stop
    0 < n ∧ start+n ≤ a ∧ right+n ≤ b ∧ right+n = k+1-start := by
  dsimp
  omega

-- The change of index is a bijection between the original column
-- pairs and the zipped forward/reverse slices. This covers both signs.
theorem column (a b k x y : Nat) :
    let start := k+1-b
    let stop := min (k+1) a
    let n := stop-start
    let right := k+1-stop
    (x < a ∧ y < b ∧ x+y = k) ↔
      (x-start < n ∧ x = start+(x-start) ∧ y = right+(n-1-(x-start))) := by
  dsimp
  omega

end Decimal.DiagonalSlices
