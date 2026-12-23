import Std
namespace Decimal.Arrow

-- The four precision caps are maximal for two's-complement storage.
theorem widths (n p : Nat)
    (h : (n = 4 ∧ p = 9) ∨ (n = 8 ∧ p = 18) ∨
         (n = 16 ∧ p = 38) ∨ (n = 32 ∧ p = 76)) :
    10^p ≤ 2^(8*n-1) ∧ 2^(8*n-1) < 10^(p+1) := by
  rcases h with ⟨rfl,rfl⟩ | ⟨rfl,rfl⟩ | ⟨rfl,rfl⟩ | ⟨rfl,rfl⟩ <;> decide +kernel

-- A negative coefficient represented modulo the wire radix becomes
-- its 256-bit representation by setting each high bit.
theorem signExtend (z radix full : Int) (negative : z < 0)
    (fits : -radix ≤ z) (width : radix ≤ full) :
    0 ≤ z+radix ∧ z+radix < radix ∧ 0 ≤ z+full ∧
    (z+radix)+(full-radix) = z+full ∧ z+full-full = z := by
  omega

end Decimal.Arrow
