import Std

namespace KernelPairs

-- Every two consecutive rounds contain both orders. For j < 10 the
-- paired schedule covers seeds 917203 through 917222 exactly once.
theorem schedule (j : Nat) (bound : j < 10) :
    (2*j) % 2 = 0 ∧ (2*j+1) % 2 = 1 ∧
    917203 ≤ 917203 + 2*j ∧ 917203 + (2*j+1) < 917223 := by
  omega

theorem unique (j k a b : Nat) (ha : a < 2) (hb : b < 2)
    (same : 917203 + (2*j+a) = 917203 + (2*k+b)) :
    j = k ∧ a = b := by
  omega

-- m/d and n/d with shared power-of-two denominator. The remainder
-- coefficient fits in the same signed range as the positive divisor.
theorem remainderBound (n m : Nat) (hm : 0 < m) (fits : m < 2^255) :
    n % m < 2^255 ∧ n % m + m * (n / m) = n :=
  ⟨Nat.lt_trans (Nat.mod_lt n hm) fits, Nat.mod_add_div n m⟩

end KernelPairs
