import Std
namespace Decimal.Cbor

-- For a negative mantissa, major type 1 and tag 3 encode the same
-- nonnegative argument. Even the negative endpoint is representable.
theorem negative (m : Int) (lo : -(2^255) ≤ m) (hi : m < 0) :
    let arg := -m-1
    0 ≤ arg ∧ arg < 2^255 ∧ -1-arg = m ∧
      (arg < 2^64 ↔ -(2^64) ≤ m) := by
  omega

-- Both signs of the exponent need at most a 32-bit argument.
theorem scale (s : Int) (lo : -(2^31) ≤ s) (hi : s < 2^31) :
    let arg := if s > 0 then s-1 else -s
    0 ≤ arg ∧ arg < 2^32 ∧ (if s > 0 then arg+1 else -arg) = s := by
  dsimp
  split <;> omega

end Decimal.Cbor
