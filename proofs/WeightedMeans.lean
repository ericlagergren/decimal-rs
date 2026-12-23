import Std

namespace Decimal.Weighted

-- Replaying a candidate against each product is equivalent to comparing
-- the exact dot product against that candidate times the total weight.
theorem residual (a b w v q : Int) :
    (a*w-q*w)+(b*v-q*v) = a*w+b*v-q*(w+v) := by
  rw [Int.mul_add]
  omega

-- A lower quotient estimate whose error is less than one unit needs
-- only one candidate correction. Equality also settles the sticky bit.
theorem correction (n d q : Nat) (lower : q*d ≤ n) (upper : n < (q+2)*d) :
    let k := if (q+1)*d ≤ n then q+1 else q
    k*d ≤ n ∧ n < (k+1)*d ∧ (n=k*d ↔ n-k*d=0) := by
  dsimp
  split <;> simp only [Nat.add_mul, Nat.one_mul, Nat.succ_mul] at * <;> omega

-- Bounding the scaled estimate by 10^81 and each prefix relative error
-- by 10^-90 leaves less than one unit even with two truncated prefixes.
theorem guard : 10^81*(2*10^90+1) < (10^90)^2 ∧
    (10^81+1)/10^9 < 2^256 ∧ (10^108+1)*10^14 < 10^124 := by decide +kernel

end Decimal.Weighted
