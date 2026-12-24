import Std

namespace Decimal.RationalDecimal

-- One guarded long-division step. The remainder is carried into the
-- next block, so a nonzero discarded tail cannot turn into an exact tie.
theorem block (n q d r radix : Nat) (h : n = q*d+r) :
    n*radix = (q*radix + (r*radix)/d)*d + (r*radix)%d := by
  rw [h, Nat.add_mul, Nat.add_mul, Nat.mul_right_comm q d radix,
    Nat.add_assoc, Nat.add_comm (_ / d * d), Nat.mul_comm (_ / d), Nat.mod_add_div]

theorem workspace (r : Nat) (hr : r < 2^256) :
    r * 10^19 < 2^512 := by
  exact Nat.lt_of_le_of_lt (Nat.mul_le_mul_right _ (Nat.le_of_lt hr)) (by decide +kernel)

end Decimal.RationalDecimal
