import Std

namespace Decimal.TrigReduction

-- The integer square check in reciprocal bounds the linear error.
-- x stands for L*z, t for the truncated sum, e for 2^27. This also
-- works after clearing a common denominator from all three quantities.
theorem unsquare (x t e : Nat) (ht : 0 < t)
    (upper : x*x ≤ t*t+t*e) (lower : t*t ≤ x*x+t*e) :
    x ≤ t+e ∧ t ≤ x+e := by
  constructor
  · apply Decidable.byContradiction
    intro h
    have a := Nat.mul_lt_mul_of_pos_left (show t+e < x by omega) ht
    have b := Nat.mul_le_mul_right x (show t ≤ x by omega)
    rw [Nat.mul_add] at a
    omega
  · apply Decidable.byContradiction
    intro h
    have a := Nat.mul_lt_mul_of_pos_left (show x+e < t by omega) ht
    have b := Nat.mul_le_mul_right x (show x ≤ t by omega)
    rw [Nat.mul_add] at a
    omega

-- L > 2^24. After restoring the truncated quantities and the tail,
-- even a factor two for normalization fits the 32-unit allowance.
theorem reciprocal_budget (l residual restored : Nat) (hl : 2^24 ≤ l)
    (hr : residual ≤ 2^27) (ht : restored ≤ residual + 2*l + 2) :
    2*restored < 32*l := by omega

-- If the reciprocal is enclosed, multiplying by the exact numerator
-- preserves its enclosure. Endpoint agreement determines the entire
-- floor quotient, including all fractional digits, before taking mod 4.
theorem quotient (m n u exact : Nat) (hu : 0 < u)
    (low : m*n ≤ exact + 32*n) (high : exact ≤ m*n + 32*n)
    (agree : (m*n-32*n)/u = (m*n+32*n)/u) :
    exact/u = (m*n-32*n)/u := by
  have a : (m*n-32*n)/u ≤ exact/u := (Nat.le_div_iff_mul_le hu).2
    (Nat.le_trans (Nat.div_mul_le_self _ _) (by omega))
  have b : exact/u ≤ (m*n+32*n)/u := (Nat.le_div_iff_mul_le hu).2
    (Nat.le_trans (Nat.div_mul_le_self _ _) high)
  omega

-- The centered decomposition reconstructs the accepted scaled floor.
-- An increment of the quadrant wraps correctly even at quadrant three.
theorem center (q r scale : Int) (hr : 0 ≤ r) (hs : r < scale) :
    let k := if 2*r > scale then q+1 else q
    let d := if 2*r > scale then r-scale else r
    k*scale+d = q*scale+r ∧ -scale ≤ 2*d ∧ 2*d ≤ scale ∧
    k%4 = (if 2*r > scale then (q%4+1)%4 else q%4) := by
  dsimp
  split
  · rw [Int.add_mul, Int.one_mul]
    omega
  · omega

-- The bit cap comes from 10^3 < 2^10. Include guard bits and both
-- ceiling divisions. The leaf products then fit u64 on every target.
theorem term_count (exp places coeffBits k n : Int)
    (he : -100000 ≤ exp) (hp : places ≤ 100000)
    (hc : 3*coeffBits ≤ 10*(1572865-exp)+2)
    (hk : k ≤ coeffBits+(10*max (exp+places) 0+2)/3+48)
    (hn : n = (k+64+46)/47+1) : n < 120000 := by omega

theorem leaf (i : Nat) (hi : i < 120000) :
    (6*i-5)*(2*i-1)*(6*i-1) < 2^64 ∧ i*i*i < 2^64 ∧
    13591409 + 545140134*i < 2^64 := by
  have a := Nat.mul_le_mul (Nat.mul_le_mul
    (show 6*i-5 ≤ 720000 by omega) (show 2*i-1 ≤ 240000 by omega))
    (show 6*i-1 ≤ 720000 by omega)
  have b := Nat.mul_le_mul (Nat.mul_le_mul (Nat.le_of_lt hi) (Nat.le_of_lt hi)) (Nat.le_of_lt hi)
  omega

-- Absolute numerator and denominator enclosures give outward bounds
-- for the tangent magnitude, by cross multiplication before rounding.
theorem tangent (s c e a b : Nat) (hs : s-e ≤ a ∧ a ≤ s+e)
    (hc : c-e ≤ b ∧ b ≤ c+e) (hp : e < c) :
    0 < b ∧ (s-e)*b ≤ a*(c+e) ∧ a*(c-e) ≤ (s+e)*b :=
  ⟨by omega, Nat.mul_le_mul hs.1 hc.2, Nat.mul_le_mul hs.2 hc.1⟩

-- Includes the extra factor from the reciprocal's angular units.
theorem table_budget : 7 * 2^128 + 4096*10^32 < 2^25 * 10^32 := by decide

end Decimal.TrigReduction
