import Std

namespace Decimal.RationalMiddle

-- l0+B*l1 and h0+B*h1 are the low and high subproducts.
-- t0+B*t1 is the correction with its sign included in each half.
theorem overlap (l0 l1 h0 h1 t0 t1 B : Int) :
    let s := l1+h0
    l0+B*((s+l0+t0)+B*((s+h1+t1)+B*h1)) =
      (l0+B*l1)+B*((l0+B*l1)+(h0+B*h1)+(t0+B*t1)+B*(h0+B*h1)) := by
  dsimp
  simp only [Int.mul_add]
  omega

-- The low digit can have a signed carry even though the final
-- middle coefficient (the two mixed products) is nonnegative.
theorem propagate (x y l h c d r k B : Int)
    (low : x = l+B*c) (high : y = h+B*d) (step : h+c = r+B*k) :
    x+B*y = l+B*(r+B*(d+k)) := by
  have a := congrArg (fun v => B*v) step
  dsimp at a
  rw [low,high]
  simp only [Int.mul_add] at *
  omega

theorem finalCarry (l r t B : Int) (hb : 1 < B)
    (hl : l < B) (hr : r < B) (h : 0 ≤ l+B*(r+B*t)) : 0 ≤ t := by
  apply Classical.byContradiction
  intro ht
  have hn := Int.mul_le_mul_of_nonneg_left (show t ≤ -1 by omega) (show 0 ≤ B by omega)
  rw [Int.mul_neg_one] at hn
  have hm := Int.mul_le_mul_of_nonneg_left (show r+B*t ≤ -1 by omega) (show 0 ≤ B by omega)
  rw [Int.mul_neg_one] at hm
  omega

theorem carrySplit (p c : Nat) :
    p+c = (p%2^64+c)%2^64 + 2^64*(p/2^64+(p%2^64+c)/2^64) := by omega

end Decimal.RationalMiddle
