import Std

namespace Decimal.SymmetricVariance

-- Both transposed terms have the same radix exponent. Their sum can
-- be computed with one multiplication after doubling a signed digit.
theorem cross (x y : Int) (i j : Int) :
    i+j = j+i ∧ x*y+y*x = x*(y*2) := by
  rw [Int.mul_comm y x, ← Int.mul_assoc]
  omega

-- Each radix digit contributes less than 10^18 per observation.
theorem bound (a b n : Nat) (hn : n < 2^64)
    (ha : a ≤ n*10^18) (hb : b ≤ n*10^18) :
    2*b < 2^127 ∧ a*(2*b) < 2^256 := by
  have h1 : a < 2^124 := by omega
  have h2 : 2*b < 2^125 := by omega
  have h := Nat.mul_le_mul (Nat.le_of_lt h1) (Nat.le_of_lt h2)
  omega

end Decimal.SymmetricVariance
