import Std

/- Integer model for `ratio` in crates/numkit/src/fixed/kernel.rs. The output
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

namespace Decimal.MixedScale

-- checked_mul_to discards sa + sb - out digits. All intermediate
-- operations fit i32. The same-scale call has exactly its original cut.
theorem product_cut (sa sb out : Int)
    (ha : -32768 ≤ sa ∧ sa ≤ 32767) (hb : -32768 ≤ sb ∧ sb ≤ 32767)
    (ho : -32768 ≤ out ∧ out ≤ 32767) :
    -65536 ≤ sa + sb ∧ sa + sb ≤ 65534 ∧
    -98303 ≤ sa + sb - out ∧ sa + sb - out ≤ 98302 ∧
    -(sa + sb) + out = -(sa + sb - out) ∧ sa + sa - sa = sa := by
  omega

-- Bound the absolute product by the square of the magnitude of MIN.
-- Once the decimal divisor exceeds twice that bound the quotient is
-- zero and the exact remainder lies strictly below the midpoint.
theorem small_product (a b bound cut tiny : Nat)
    (ha : a ≤ bound) (hb : b ≤ bound)
    (h : 2 * (bound * bound) < 10^tiny) (hc : tiny ≤ cut) :
    a*b / 10^cut = 0 ∧ a*b % 10^cut = a*b ∧ 2*(a*b) < 10^cut := by
  have m := Nat.mul_le_mul ha hb
  have d : 10^tiny ≤ 10^cut := Nat.pow_le_pow_right (by decide) hc
  have lt : a*b < 10^cut := by omega
  exact ⟨Nat.div_eq_of_lt lt, Nat.mod_eq_of_lt lt, by omega⟩

-- For expansion even the smallest nonzero product exceeds the largest
-- signed magnitude. Zero is handled before the overflow shortcut.
theorem expansion (m bound places threshold : Nat) (nz : 0 < m)
    (h : bound < 10^threshold) (hp : threshold ≤ places) :
    bound < m * 10^places := by
  calc
    bound < 10^threshold := h
    _ ≤ 10^places := Nat.pow_le_pow_right (by decide) hp
    _ ≤ m * 10^places := by simpa using Nat.mul_le_mul_right (10^places) nz

-- Both shortcut conditions for each of the four macro instantiations.
def valid (bits tiny overflow : Nat) : Prop :=
  let bound := 2^(bits-1)
  2 * (bound * bound) < 10^tiny ∧ bound < 10^overflow

theorem thresholds :
    valid 32 19 10 ∧ valid 64 39 19 ∧ valid 96 58 29 ∧ valid 128 77 39 := by
  unfold valid
  decide +kernel

end Decimal.MixedScale
