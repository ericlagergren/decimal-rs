import Std

namespace Decimal.ElementaryWorkspace

-- Each live product column fits a u128 including both carries.
theorem column (x y acc carry : Nat)
    (hx : x < 2^64) (hy : y < 2^64) (ha : acc < 2^64) (hc : carry < 2^64) :
    x * y + acc + carry < 2^128 := by
  have h := Nat.mul_le_mul (show x ≤ 2^64 - 1 by omega) (show y ≤ 2^64 - 1 by omega)
  omega

-- Cancellation before restoring the fixed-point scale discards no
-- information needed for any integer quotient, even at an exact boundary.
theorem rescale (x : Nat) : x / 2^128 / 5^128 = x / 10^128 := by
  rw [Nat.div_div_eq_div_mul, ← Nat.mul_pow]

-- An overestimated quotient digit at the subtract stage needs exactly
-- one add-back if the signed residual lies in [-d,0).
theorem addBack (x q d : Nat) (h : x < (q+1)*d) (l : (q+1)*d ≤ x+d) :
    x / d = q ∧ x % d = x + d - (q+1)*d := by
  rw [Nat.add_mul, Nat.one_mul] at h l ⊢
  have he : x / d = q := Nat.div_eq_of_lt_le (by omega) (by rw [Nat.add_mul, Nat.one_mul]; omega)
  have hm := Nat.div_add_mod x d
  rw [he, Nat.mul_comm d q] at hm
  exact ⟨he, by omega⟩

end Decimal.ElementaryWorkspace
