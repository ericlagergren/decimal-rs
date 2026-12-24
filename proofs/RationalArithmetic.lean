import Std

namespace Decimal.RationalArithmetic

-- b,d are the denominator cofactors, g is the common factor.
-- t/h and g/h are the exact quotients u and v in the implementation.
theorem addition (a b c d g h u v : Int)
    (ht : a*d+c*b = u*h) (hg : g = v*h) :
    u*((b*g)*(d*g)) = (a*(d*g)+c*(b*g))*(b*d*v) := by
  rw [← Int.mul_assoc a, ← Int.mul_assoc c, ← Int.add_mul, ht, hg]
  ac_rfl

-- The same product identity covers division after swapping c and d.
theorem cross (a b c d g h : Int) :
    (a*c)*((b*h)*(d*g)) = ((a*g)*(c*h))*(b*d) := by
  ac_rfl

-- Both terms may have the minimum signed numerator.
theorem capacity (a b c d : Nat) (ha : a ≤ 2^127) (hc : c ≤ 2^127)
    (hb : b ≤ 2^128-1) (hd : d ≤ 2^128-1) :
    a*d+c*b < 2^256 := by
  exact Nat.lt_of_le_of_lt (Nat.add_le_add (Nat.mul_le_mul ha hd)
    (Nat.mul_le_mul hc hb)) (by decide +kernel)

end Decimal.RationalArithmetic
