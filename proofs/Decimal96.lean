import Std

namespace Decimal.Interchange96

-- General decimal interchange parameters and the endpoints of the
-- stored exponent field, IEEE 754-2019 Table 3.6 at 96 bits.
theorem parameters :
    9*96/32-2 = 25 ∧ 3*2^(96/16+3) = 1536 ∧
    (2-1536-25 : Int) = -1559 ∧ 1536+1-25 = 1512 ∧
    1512+1559 = 3*2^10-1 ∧ 15*96/16-10 = 80 := by decide

-- The steering case has 81 explicit bits after the leading 100.
theorem steering (m : Nat) (lo : 2^83 ≤ m) (hi : m < 10^25) :
    m - 2^83 < 2^81 ∧ 2^83 + (m - 2^83) = m := by
  omega

-- The eight DPD declets split into six below the 10^18 boundary
-- and two plus the leading digit above it. Both pieces fit in u64.
theorem split (m : Nat) (hi : m < 10^25) :
    m / 10^18 < 10^7 ∧ m % 10^18 < 2^64 ∧
      (m / 10^18)*10^18 + m % 10^18 = m := by
  omega

-- Bound the required 18-digit bins including 20 count digits.
theorem bins :
    1536+1559+1+20 ≤ 175*18 ∧ 2*(1536+1559+1)+20 ≤ 347*18 := by decide

end Decimal.Interchange96
