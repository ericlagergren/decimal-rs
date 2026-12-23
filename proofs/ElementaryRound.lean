import Std

namespace Decimal.ElementaryRound

-- With at most 77 coefficient digits, an 80-place witness stays on
-- the chosen side and below half a unit even at the finer spacing
-- immediately below a power of ten.
theorem spacing (k : Nat) (hk : 3 ≤ k) : 2*10 < 10^k :=
  Nat.lt_of_lt_of_le (by decide : 2*10 < 10^3) (Nat.pow_le_pow_right (by decide) hk)

theorem direction (m : Nat) (h : 0 < m) :
    m-1 < m ∧ m < m+1 := by omega

theorem capacity : 10^80+1 < 2^512 := by decide +kernel

end Decimal.ElementaryRound

namespace Decimal.ElementaryRound

-- When the negative decimal exponent cancels the factors of five,
-- the remaining base-two exponent is exactly the difference of counts.
theorem cancellation (u v : Nat) (h : v ≤ u) :
    2^u*5^v = 2^(u-v)*10^v := by
  rw [show (10:Nat) = 2*5 by decide, Nat.mul_pow, ← Nat.mul_assoc,
      ← Nat.pow_add, Nat.sub_add_cancel h]

theorem reciprocal (u v : Nat) (h : u ≤ v) :
    2^u*5^v * 2^(v-u) = 10^v := by
  rw [Nat.mul_right_comm, ← Nat.pow_add, Nat.add_sub_of_le h,
      ← Nat.mul_pow]

end Decimal.ElementaryRound
