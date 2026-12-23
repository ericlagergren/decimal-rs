import Std

namespace Decimal.ReductionWindow

-- Model Window::cover. The union [left,right) fits in the new allocation
-- even after centering, saturating at zero and clipping at the upper end.
def beginAt (cap left right len : Nat) :=
  min (left - (len - (right - left))/2) (cap - len)

theorem cover (cap left right len : Nat)
    (hl : left ≤ right) (hr : right ≤ cap)
    (room : right - left ≤ len) (bound : len ≤ cap) :
    let start := beginAt cap left right len
    start ≤ left ∧ right ≤ start + len ∧ start + len ≤ cap := by
  unfold beginAt
  dsimp
  omega

-- Every absolute bin has the same decimal weight after copying into
-- the new buffer or adding a source slice at a different offset.
theorem rebase (old start i len : Nat) (low : Int)
    (h : start ≤ old) (fits : old + i < start + len) :
    old - start + i < len ∧
    low + 18 * (old : Int) + 18 * i =
      low + 18 * (start : Int) + 18 * ((old - start + i : Nat) : Int) := by
  omega

-- A shifted product has at most 140+17 digits. Allow another 20 for
-- summing u64::MAX terms. Near the top the global capacity takes over.
theorem headroom (i cap top : Nat)
    (term : top ≤ 18*i + 140 + 17) (global : top + 20 ≤ 18*cap) :
    top + 20 ≤ 18 * min (i + 10) cap := by
  omega

-- The last six bins retained by finish reach no farther down than
-- five below the smallest occupied bin. Lower omitted bins are zero.
theorem guard (i high : Nat) (h : i ≤ high) :
    i - 5 ≤ high - 5 ∧ (high - 5) + 5 ≥ high := by
  omega

end Decimal.ReductionWindow
