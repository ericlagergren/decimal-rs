import Std

namespace Decimal.GuardDigits

-- Extending a division by a block of digits preserves the Euclidean
-- identity. The next block is the quotient of the old remainder times k.
theorem append (n d q r k : Nat) (h : n = q*d+r) (hd : 0 < d) :
    n*k = (q*k + r*k/d)*d + r*k%d ∧ r*k%d < d := by
  constructor
  · rw [h, Nat.add_mul, Nat.add_mul, Nat.add_assoc,
        Nat.mul_right_comm q d k, Nat.mul_comm (r*k/d) d, Nat.div_add_mod]
  · exact Nat.mod_lt _ hd

-- Every remainder scaled by 19 or fewer decimal places fits in the
-- eight-word accumulator, including a divisor of magnitude 2^255.
theorem scratch (r d k : Nat) (hr : r < d) (hd : d ≤ 2^255)
    (hk : k ≤ 10^19) : r*k < 2^512 := by
  have := Nat.mul_le_mul (Nat.le_trans (Nat.le_of_lt hr) hd) hk
  omega

-- Removing a trailing zero shifts only the preferred exponent.
theorem trim (q k : Nat) (hz : q % 10 = 0) :
    q / 10 * 10^(k+1) = q * 10^k := by
  have h := Nat.div_add_mod q 10
  rw [Nat.pow_succ, ← Nat.mul_assoc, Nat.mul_right_comm,
      Nat.mul_comm (q / 10) 10, show 10 * (q / 10) = q by omega]

end Decimal.GuardDigits
