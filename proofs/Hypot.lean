import Std

namespace Decimal.Hypot

-- At equal exponents all signed inputs, including three copies of
-- the most negative 256-bit integer, fit an unsigned 512-bit sum.
theorem full (a b c : Nat) (ha : a ≤ 2^255) (hb : b ≤ 2^255)
    (hc : c ≤ 2^255) : a*a+b*b+c*c < 2^512 := by
  have t := Nat.add_le_add (Nat.add_le_add (Nat.mul_le_mul ha ha)
    (Nat.mul_le_mul hb hb)) (Nat.mul_le_mul hc hc)
  exact Nat.lt_of_le_of_lt t (by decide +kernel)

-- The compact alignment path is also within the 124-digit contract
-- of scale_256. This bound includes all three terms together.
theorem compact (a b c : Nat) (ha : a ≤ 10^39 * 10^22)
    (hb : b ≤ 10^39 * 10^22) (hc : c ≤ 10^39 * 10^22) :
    a*a+b*b+c*c < 10^124 := by
  have t := Nat.add_le_add (Nat.add_le_add (Nat.mul_le_mul ha ha)
    (Nat.mul_le_mul hb hb)) (Nat.mul_le_mul hc hc)
  exact Nat.lt_of_le_of_lt t (by decide +kernel)

theorem alignment (m k : Nat) : (m*10^k)*(m*10^k) = m*m*10^(2*k) := by
  rw [Nat.two_mul, Nat.pow_add]
  ac_rfl

-- The ten-bin prefix used by slice norms is also safe for the block root.
theorem prefixBound : (2*10^90+10^9)*10^9 < 2^512 := by decide +kernel

end Decimal.Hypot
