import Std

/- Integer model for the branches in src/fixed/mixed.rs. The output
   coefficient is round((a*b/d) * 10^(out + sd - sa - sb)). -/
namespace Decimal.MixedScale
set_option exponentiation.threshold 1024
set_option maxRecDepth 4096

theorem product (a b : Nat) (ha : a ≤ 2^255) (hb : b ≤ 2^255) :
    a*b ≤ 2^510 := by
  rw [show (510:Nat) = 255+255 from rfl, Nat.pow_add]
  exact Nat.mul_le_mul ha hb

theorem scale_bound (sa sb sd out : Int)
    (ha : -32768 ≤ sa ∧ sa ≤ 32767) (hb : -32768 ≤ sb ∧ sb ≤ 32767)
    (hd : -32768 ≤ sd ∧ sd ≤ 32767) (ho : -32768 ≤ out ∧ out ≤ 32767) :
    -131070 ≤ out + sd - sa - sb ∧ out + sd - sa - sb ≤ 131070 := by
  omega

theorem large_shift (m k : Nat) (hm : 1 ≤ m) (hk : 155 ≤ k) :
    2^512 ≤ m * 10^k := by
  calc
    2^512 ≤ 10^155 := by decide +kernel
    _ ≤ 10^k := Nat.pow_le_pow_right (by decide) hk
    _ ≤ m * 10^k := by simpa using Nat.mul_le_mul_right (10^k) hm

-- Rejecting expansion overflow on the numerator cannot lose a valid result.
theorem numerator_overflow (n d : Nat) (hn : 2^512 ≤ n) (hd : d ≤ 2^255)
    (pos : 0 < d) : 2^255 < n / d := by
  apply (Nat.le_div_iff_mul_le pos).mpr
  have h := Nat.mul_le_mul_left (2^255+1) hd
  omega

-- An overflowing denominator is always strictly beyond the midpoint.
theorem denominator_overflow (n d : Nat) (hn : n ≤ 2^510) (hd : 2^512 ≤ d) :
    n / d = 0 ∧ 2*n < d := by
  exact ⟨Nat.div_eq_of_lt (by omega), by omega⟩

-- A complement comparison avoids doubling the full-width remainder.
theorem midpoint (n d : Nat) (hd : 0 < d) :
    let r := n % d
    (r < d-r ↔ 2*r < d) ∧ (r = d-r ↔ 2*r = d) ∧ (r > d-r ↔ 2*r > d) := by
  have := Nat.mod_lt n hd
  dsimp
  omega

end Decimal.MixedScale
