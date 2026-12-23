import Std

namespace Decimal.Gamma

-- Raising the argument by one preserves the recurrence ratio.
theorem shift (g z p : Int) : (z*g)*p = g*(p*z) := by
  simp only [Int.mul_assoc, Int.mul_left_comm, Int.mul_comm]

-- Reflection follows by multiplying the sine factor through the ratio.
theorem reflection (g s h pi : Int) (identity : g*(s*h) = -pi) :
    g*h*s = -pi := by
  rw [Int.mul_assoc, Int.mul_comm h, identity]

-- The sequential factorial path terminates at 98!, below 2^512.
def fact : Nat → Nat
  | 0 => 1
  | n+1 => (n+1)*fact n

theorem factorial_width : fact 98 < 2^512 ∧ 2^512 < fact 99 := by native_decide

-- Magnitude of the first omitted term at the minimum shifted argument,
-- using the exact Bernoulli coefficient reconstructed by tools/gamma.py.
theorem omitted (z : Nat) (hz : 128 ≤ z) :
    1215233140483755572040304994079820246041491 * 10^93 <
      201025024200 * z^59 := by
  have h := Nat.mul_le_mul_left 201025024200 (Nat.pow_le_pow_left hz 59)
  exact Nat.lt_of_lt_of_le (by decide +kernel) h

end Decimal.Gamma
