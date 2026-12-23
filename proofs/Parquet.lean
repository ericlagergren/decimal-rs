import Std

namespace Decimal.Parquet

-- Testing the bits below the sign bit on a negative two's-complement
-- coefficient uses magnitude minus one, including the minimum signed value.
theorem signedWidth (n : Int) (bound : Nat) (hb : 0 < bound) :
    (-(bound : Int) ≤ n ∧ n < bound) ↔
    (if n < 0 then -n-1 else n) < bound := by
  split <;> omega

-- An integer with k significant bits below its sign bit needs exactly
-- ceil((k+1)/8) bytes. This also covers 0 and -1 when k is zero.
theorem minimalWidth (k : Nat) :
    let w := (k+1+7)/8
    1 ≤ w ∧ k+1 ≤ 8*w ∧ 8*(w-1) < k+1 := by
  omega

end Decimal.Parquet
