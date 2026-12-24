import Std

namespace Decimal.SparseMoments

-- n*sum(x*y) - sum(x)*sum(y), before either denominator.
def centered (n dot sx sy : Int) := n*dot - sx*sy

-- Partition either axis at any slot. Both sparse columns and dense
-- windows retain the same centered numerator if the partial sums agree.
theorem distribute (n xy zw x y z w : Int) :
    centered n (xy+zw) (x+z) (y+w) =
    n*xy + n*zw - (x*y + x*w + (z*y + z*w)) := by
  unfold centered
  rw [Int.mul_add, Int.add_mul, Int.mul_add, Int.mul_add]

-- The two-column specialization uses one copy of each off-diagonal
-- pair, with one weight doubled. Both copies have the same radix scale.
theorem symmetric (x y : Int) :
    x*(y*2) = x*y + y*x := by
  rw [Int.mul_comm y x, ← Int.mul_add]
  have h : y*2 = y+y := by omega
  rw [h]

theorem doubled (v : Int) (bound : -(2^124) < v ∧ v < 2^124) :
    -(2^125) < v*2 ∧ v*2 < 2^125 := by
  omega

-- Compute the span in i64 even with opposite signed i32 exponents.
theorem span (lo hi : Int) (a : -(2^31) ≤ lo) (b : hi < 2^31)
    (order : lo ≤ hi) :
    0 ≤ hi-lo ∧ hi-lo < 2^63 ∧
    (hi-lo ≥ 288 → lo/18 + 16 ≤ hi/18) := by
  omega

end Decimal.SparseMoments
