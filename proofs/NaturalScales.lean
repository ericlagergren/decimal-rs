import Std

namespace Decimal.NaturalScales

-- The dispatch compares i16 scales after widening to i32.
theorem widened (s b : Int) (hs : -32768 ≤ s ∧ s ≤ 32767)
    (hb : -32768 ≤ b ∧ b ≤ 32767) :
    (-2147483648 ≤ s+b ∧ s+b ≤ 2147483647) ∧
    (-2147483648 ≤ s-b ∧ s-b ≤ 2147483647) := by omega

-- A product at its natural scale requires neither shifting nor rounding.
theorem exact (a b s t out : Int) (h : s + t = out) :
    -(s+t) = -out ∧ a*b * (10:Int)^(out-s-t).toNat = a*b := by
  rw [show out-s-t = 0 by omega]
  simp [h]

-- Overflow of checked_mul cannot hide a representable signed result,
-- including the asymmetric endpoint -2^127.
theorem reject (a b bound : Int) (hb : bound ≤ 2^127)
    (h : a*b < -(2^127) ∨ 2^127 ≤ a*b) :
    ¬ (-bound ≤ a*b ∧ a*b < bound) := by omega

-- In ratio, the quotient, remainder and divisor are all unchanged.
-- These determine the last digit, zero remainder and midpoint comparison.
theorem unshifted (a b : Nat) (s t out : Int) (h : s-t = out) :
    let k := -s - (-t) - (-out)
    let n := a * 10^k.toNat
    let d := b * 10^(-k).toNat
    (n / d, n % d, d) = (a / b, a % b, b) := by
  have zero : -s - (-t) - (-out) = 0 := by omega
  simp only [zero]
  simp

end Decimal.NaturalScales
