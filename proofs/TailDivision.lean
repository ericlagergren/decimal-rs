import Std

namespace Decimal.TailDivision
set_option exponentiation.threshold 512

-- At level k the continued fraction adds at most 32 units. The
-- unused eighth quotient word vanishes before normalization as well.
theorem sevenWords (d k : Nat) (hd : 8*10^128 ≤ d) (hk : k ≤ 512) :
    k*10^256 / (2*d) < 2^(64*7) := by
  apply (Nat.div_lt_iff_lt_mul (by omega : 0 < 2*d)).mpr
  omega

-- If the top 448 dividend bits form a remainder below the divisor,
-- scaling both sides by a power of two preserves this invariant.
theorem normalize (x y s : Nat) (hy : 0 < y) (hs : 0 < s)
    (h : x / y < 2^(64*7)) : x*s / 2^(64*7) < y*s := by
  have a := Nat.mul_lt_mul_of_pos_right ((Nat.div_lt_iff_lt_mul hy).mp h) hs
  rw [Nat.mul_assoc, Nat.mul_comm (2^(64*7))] at a
  exact (Nat.div_lt_iff_lt_mul (by decide)).mpr a

end Decimal.TailDivision
