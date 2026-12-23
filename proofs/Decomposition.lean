import Std

namespace Decimal.Decomposition

-- Truncate at the chosen decimal place and put both outputs back at
-- the source exponent. The remainder is strictly less than one unit.
theorem split (m n : Nat) :
    let unit := 10^n
    let whole := (m / unit) * unit
    whole + (m - whole) = m ∧ m - whole < unit := by
  dsimp
  have h := Nat.mod_add_div m (10^n)
  rw [Nat.mul_comm (10^n)] at h
  have hr := Nat.mod_lt m (Nat.pow_pos (by decide : 0 < 10) (n := n))
  omega

-- Removing one factor from numerator and denominator preserves the ratio.
theorem cancel (m d k : Nat) : (m*k)*d = m*(d*k) := by
  rw [Nat.mul_assoc, Nat.mul_comm k]

-- Any representable reduced ratio must satisfy 10^scale ≤ 2^510.
theorem limit (m d n scale : Nat) (hm : m ≤ 2^255) (hd : d ≤ 2^255)
    (hn : 1 ≤ n) (h : m*d = 10^scale*n) : scale < 154 := by
  have h1 := Nat.mul_le_mul hm hd
  have h2 := Nat.mul_le_mul_left (10^scale) hn
  rw [Nat.mul_one] at h2
  apply Nat.lt_of_not_ge
  intro h3
  have h4 := Nat.pow_le_pow_right (by decide : 0 < 10) h3
  omega

end Decimal.Decomposition
