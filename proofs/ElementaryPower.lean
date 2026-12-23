import Std

namespace Decimal.ElementaryPower

set_option exponentiation.threshold 512

-- Domain of the exact-power path. Native successes always fit the
-- decimal bound, which is strictly inside the 512-bit range.
theorem limits : 2^128 < 10^153 ∧ 2^508 < 10^153 ∧ 10^153 < 2^509 ∧
    2^509 < 2^512 := by decide +kernel

-- If b is the index of the leading bit, m^n has at least b*n+1 bits.
theorem reject (m b n : Nat) (h : 2^b ≤ m) (large : 509 ≤ b*n) :
    10^153 ≤ m^n := by
  calc
    10^153 ≤ 2^509 := Nat.le_of_lt limits.2.2.1
    _ ≤ 2^(b*n) := Nat.pow_le_pow_right (by decide) large
    _ = (2^b)^n := by rw [Nat.pow_mul]
    _ ≤ m^n := Nat.pow_le_pow_left h n

-- The leading one initializes the accumulator to m. For either next
-- bit, squaring and conditionally multiplying appends it to the prefix.
theorem appendBit (m p : Nat) :
    (m^p)*(m^p) = m^(2*p) ∧ (m^p)*(m^p)*m = m^(2*p+1) := by
  rw [Nat.two_mul, Nat.pow_succ, Nat.pow_add]
  exact ⟨rfl, rfl⟩

-- At a step with k suffix bits still to come the prefix is n / 2^k.
-- Neither its square nor its product may overflow on an admissible result.
theorem prefixFits (m n k : Nat) (hm : 0 < m) (fits : m^n < 10^153) :
    m^(n / 2^k) < 2^512 ∧ m^(2*(n / 2^(k+1))) < 2^512 := by
  have cap : m^n < 2^512 := Nat.lt_trans fits (Nat.lt_trans limits.2.2.1 limits.2.2.2)
  have h := Nat.div_le_self n (2^k)
  refine ⟨Nat.lt_of_le_of_lt (Nat.pow_le_pow_right hm h) cap, ?_⟩
  rw [Nat.pow_succ, ← Nat.div_div_eq_div_mul]
  exact Nat.lt_of_le_of_lt (Nat.pow_le_pow_right hm (by omega)) cap

end Decimal.ElementaryPower
