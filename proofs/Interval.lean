import Std

namespace Decimal.Interval

-- Work in a common integer unit. Each finite decimal admits this
-- representation. The hypotheses on lo and hi are the scalar rounding
-- contracts at the corners, so no floating arithmetic occurs in the proof.
def between (a x b : Int) := a ≤ x ∧ x ≤ b

theorem sum_difference (a x b c y d : Int)
    (hx : between a x b) (hy : between c y d) :
    between (a+c) (x+y) (b+d) ∧ between (a-d) (x-y) (b-c) := by
  unfold between at *
  omega

-- Multiplication by a scalar is monotone or antitone.
theorem line (a x b m : Int) (hx : between a x b) :
    between (a*m) (x*m) (b*m) ∨ between (b*m) (x*m) (a*m) := by
  rcases Int.le_total 0 m with h | h
  · exact Or.inl ⟨Int.mul_le_mul_of_nonneg_right hx.1 h, Int.mul_le_mul_of_nonneg_right hx.2 h⟩
  · exact Or.inr ⟨Int.mul_le_mul_of_nonpos_right hx.2 h, Int.mul_le_mul_of_nonpos_right hx.1 h⟩

-- Includes multiplication by setting the addend interval to [0,0].
theorem fused (a x b c y d e z f lo hi : Int)
    (hx : between a x b) (hy : between c y d) (hz : between e z f)
    (ac : between (lo-e) (a*c) (hi-f)) (ad : between (lo-e) (a*d) (hi-f))
    (bc : between (lo-e) (b*c) (hi-f)) (bd : between (lo-e) (b*d) (hi-f)) :
    between lo (x*y+z) hi := by
  have p := line a x b c hx
  have q := line a x b d hx
  have r := line c y d x hy
  rw [Int.mul_comm c x, Int.mul_comm y x, Int.mul_comm d x] at r
  unfold between at *
  omega

-- Cross multiplication avoids any assumption of a terminating quotient.
-- lo and hi are in quotient units, x includes the output scale factor.
theorem positive_divisor (a x b c y d lo hi : Int)
    (hx : between a x b) (hy : between c y d) (hc : 0 < c)
    (l : lo*c ≤ a ∧ lo*d ≤ a) (u : b ≤ hi*c ∧ b ≤ hi*d) :
    0 < y ∧ between (lo*y) x (hi*y) := by
  have p := line c y d lo hy
  have q := line c y d hi hy
  rw [Int.mul_comm c lo, Int.mul_comm y lo, Int.mul_comm d lo] at p
  rw [Int.mul_comm c hi, Int.mul_comm y hi, Int.mul_comm d hi] at q
  unfold between at *
  omega

theorem negative_divisor (a x b c y d lo hi : Int)
    (hx : between a x b) (hy : between c y d) (hd : d < 0)
    (l : b ≤ lo*c ∧ b ≤ lo*d) (u : hi*c ≤ a ∧ hi*d ≤ a) :
    y < 0 ∧ between (hi*y) x (lo*y) := by
  have p := line c y d lo hy
  have q := line c y d hi hy
  rw [Int.mul_comm c lo, Int.mul_comm y lo, Int.mul_comm d lo] at p
  rw [Int.mul_comm c hi, Int.mul_comm y hi, Int.mul_comm d hi] at q
  unfold between at *
  omega

end Decimal.Interval
