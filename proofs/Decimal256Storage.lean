import Std

namespace Decimal.Storage256

-- Largest exponent minus least quantum, with 70 significant digits.
-- The dot product can contain twice as many digits. The count adds 20.
def span : Nat := 1572795 + 1572932 + 70

theorem capacities :
    span + 20 ≤ 18 * 174768 ∧ 2 * span + 20 ≤ 18 * 349535 ∧
    140 + 17 ≤ 10 * 18 := by
  unfold span
  decide

-- A term inside the digit span addresses a slot inside both the
-- chosen prefix and the caller's backing buffer.
theorem bufferIndex (available words digits offset : Nat)
    (enough : words ≤ available) (room : digits + 20 ≤ 18 * words)
    (live : offset < digits) :
    offset / 18 < words ∧ offset / 18 < available ∧
    18 * (offset / 18) + offset % 18 = offset := by
  omega

-- Preserve the signed digit value across one dense carry.
theorem carry (old add : Int)
    (a : -1000000000000000000 < old ∧ old < 1000000000000000000)
    (b : -1000000000000000000 ≤ add ∧ add ≤ 1000000000000000000) :
    -2^63 ≤ old + add ∧ old + add < 2^63 ∧
    (old + add ≥ 1000000000000000000 →
      0 ≤ old + add - 1000000000000000000 ∧
      old + add - 1000000000000000000 < 1000000000000000000 ∧
      old + add - 1000000000000000000 + 1000000000000000000 = old + add) ∧
    (old + add ≤ -1000000000000000000 →
      -1000000000000000000 < old + add + 1000000000000000000 ∧
      old + add + 1000000000000000000 ≤ 0 ∧
      old + add + 1000000000000000000 - 1000000000000000000 = old + add) := by
  omega

-- Each observation contributes at most one base-10^18 digit per
-- occupied position. The merge preflight bounds the combined count.
theorem merge (a b n m : Int)
    (count : n + m < 2^64)
    (lhs : -999999999999999999*n ≤ a ∧ a ≤ 999999999999999999*n)
    (rhs : -999999999999999999*m ≤ b ∧ b ≤ 999999999999999999*m) :
    -2^124 < a+b ∧ a+b < 2^124 ∧
    -999999999999999999*(n+m) ≤ a+b ∧ a+b ≤ 999999999999999999*(n+m) := by
  omega

end Decimal.Storage256
