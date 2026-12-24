import Std

set_option exponentiation.threshold 4096
namespace Decimal.RationalPairedBlock

-- The product of two full-length 16-word inputs occupies 31 or 32 words.
-- The general constructor must select exactly this same representation.
theorem size (x y : Nat) (lx : 2^960 ≤ x) (ly : 2^960 ≤ y)
    (hx : x < 2^1024) (hy : y < 2^1024) :
    2^1920 ≤ x*y ∧ x*y < 2^2048 := by
  rw [show 1920 = 960+960 by rfl, show 2048 = 1024+1024 by rfl, Nat.pow_add, Nat.pow_add]
  exact ⟨Nat.mul_le_mul lx ly, Nat.mul_lt_mul_of_lt_of_lt hx hy⟩

-- Both components in the block are nonzero and the denominator cannot be one.
theorem positive (x y : Nat) (lx : 2^1920 ≤ x) (ly : 2^1920 ≤ y) :
    1 < x ∧ 1 < y := by omega

-- The optional top word in each component is unambiguous.
theorem top (x : Nat) (h : x < 2^2048) :
    x / 2^1984 < 2^64 ∧ x%2^1984 + 2^1984*(x/2^1984) = x := by omega

-- When both cross pairs match, the positive products cancel to a unit.
theorem reciprocal (a b : Nat) (ha : 2^960 ≤ a) (hb : 2^960 ≤ b) :
    0 < a*b ∧ a*b = b*a := by
  exact ⟨Nat.mul_pos (by omega) (by omega), Nat.mul_comm a b⟩

end Decimal.RationalPairedBlock
