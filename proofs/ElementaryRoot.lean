import Std

namespace Decimal.ElementaryRoot

-- If the top block is below (h+1)^2, the first Newton iterate
-- (h+1)*s is strictly above the root of the entire integer.
theorem seed (n h s : Nat) (hs : 0 < s) (hh : n / (s*s) < (h+1)*(h+1)) :
    n < ((h+1)*s)*((h+1)*s) := by
  rw [Nat.mul_mul_mul_comm]
  exact (Nat.div_lt_iff_lt_mul (Nat.mul_pos hs hs)).mp hh

-- The loop terminates precisely when the current positive estimate
-- squares to a value at or below the radicand.
theorem stop (n x : Nat) (hx : 0 < x) :
    x ≤ (x + n / x) / 2 ↔ x*x ≤ n := by
  rw [← Nat.le_div_iff_mul_le hx]
  omega

-- No Newton step goes below an integer lower bound r on the root.
theorem lower (n x r : Nat) (hx : 0 < x) (hr : r*r ≤ n) :
    r ≤ (x + n / x) / 2 := by
  by_cases h : 2*r ≤ x
  · have := Nat.zero_le (n / x)
    omega
  have hprod : (2*r-x)*x ≤ r*r := by
    rw [Nat.sub_mul, Nat.sub_le_iff_le_add]
    have hsq : 2*r*x ≤ r*r+x*x := by
      rcases Nat.le_total x r with hxr | hrx
      · have hm := Nat.mul_le_mul_right (r-x) hxr
        rw [Nat.mul_sub, Nat.mul_sub, Nat.mul_comm x r] at hm
        have := Nat.mul_le_mul_left r hxr
        rw [Nat.mul_assoc 2]; omega
      · have hm := Nat.mul_le_mul_right (x-r) hrx
        rw [Nat.mul_sub, Nat.mul_sub, Nat.mul_comm x r] at hm
        have ht := Nat.mul_le_mul_left x hrx
        rw [Nat.mul_comm x r] at ht
        rw [Nat.mul_assoc 2]; omega
    exact hsq
  have := (Nat.le_div_iff_mul_le hx).mpr (Nat.le_trans hprod hr)
  omega

end Decimal.ElementaryRoot
