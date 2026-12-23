import Std

namespace Decimal.ConstGaussian

-- The tail denominator starts at x. Every continued-fraction step
-- adds a nonnegative term no greater than 512/(2*8) = 32.
theorem step (x d k : Nat) (hx : 8 * 10^128 ≤ x) (hd : x ≤ d) (hk : k ≤ 512) :
    x ≤ x + k*10^256 / (2*d) ∧ x + k*10^256 / (2*d) ≤ x + 32*10^128 := by
  have h : k*10^256 / (2*d) < 32*10^128+1 := by
    apply (Nat.div_lt_iff_lt_mul (by omega : 0 < 2*d)).mpr
    omega
  exact ⟨Nat.le_add_right _ _, Nat.add_le_add_left (Nat.le_of_lt_succ h) _⟩

-- Thus the division loop can specialize both active limb counts.
theorem widths (d k : Nat) (hd : 8*10^128 ≤ d) (hu : d ≤ (100000+32)*10^128)
    (hk : 1 ≤ k) (hm : k ≤ 512) :
    2^(64*13) ≤ k*10^256 ∧ k*10^256 < 2^(64*14) ∧
    2^(64*6) ≤ 2*d ∧ 2*d < 2^(64*7) := by
  omega

-- The numerator can be updated exactly without a new wide multiply.
theorem descend (k : Nat) : (k+1)*10^256 - 10^256 = k*10^256 := by
  omega

end Decimal.ConstGaussian

namespace Decimal.ConstGamma

-- The exact branch ends at gamma(99) = 98!, before the first
-- factorial that would exceed the eight-limb result carrier.
def factorial : Nat → Nat
  | 0 => 1
  | n+1 => (n+1) * factorial n

set_option exponentiation.threshold 512 in
set_option maxRecDepth 4096 in
theorem boundary : factorial 98 < 2^512 ∧ 2^512 ≤ factorial 99 := by
  decide

end Decimal.ConstGamma
