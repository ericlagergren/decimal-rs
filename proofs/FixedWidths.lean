import Std

/- Integer bounds for the new fixed widths. These do not depend on a
   particular division algorithm or the representation of a limb. -/
namespace Decimal.FixedWidths

-- A 17-, 29-, 39- or 77-digit candidate can exceed the signed limit. Removing
-- one more place directly from the original fraction suffices even
-- if the rounding mode increments. This does not assert exactness.
theorem retry (m d digits bits : Nat) (h : m < 10^digits * d)
    (width : (digits = 17 ∧ bits = 56) ∨ (digits = 29 ∧ bits = 96) ∨ (digits = 39 ∧ bits = 128) ∨ (digits = 77 ∧ bits = 256)) :
    m / (10*d) + 1 < 2^(bits-1) := by
  have hd : 0 < d := by
    apply Nat.lt_of_not_ge
    intro h0
    have : d = 0 := by omega
    simp [this] at h
  have bound : m / (10*d) < 10^(digits-1) := by
    apply (Nat.div_lt_iff_lt_mul (by omega : 0 < 10*d)).mpr
    rw [← Nat.mul_assoc, ← Nat.pow_succ]
    rwa [Nat.succ_eq_add_one, Nat.sub_add_cancel (by omega : 1 ≤ digits)]
  apply Nat.lt_of_le_of_lt (show m / (10*d) + 1 ≤ 10^(digits-1) by omega)
  rcases width with ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;> decide +kernel

-- Both signs of the exact product of two i128 coefficients fit.
-- The only possible widening error is the i32 scale sum.
theorem widening (a b : Nat) (ha : a ≤ 2^127) (hb : b ≤ 2^127)
    (s t : Int) (hs : -2^31 ≤ s ∧ s < 2^31) (ht : -2^31 ≤ t ∧ t < 2^31) :
    a*b < 2^255 ∧ -(s+t) = -s + -t ∧ -2^63 < -(s+t) ∧ -(s+t) < 2^63 := by
  have := Nat.mul_le_mul ha hb
  omega

-- Same-scale Fixed256 products and sums of squares fit in the exact U512
-- workspace, even if both inputs are the most negative signed coefficient.
theorem products (a b : Nat) (ha : a ≤ 2^255) (hb : b ≤ 2^255) :
    a*b < 2^512 ∧ a*a + b*b < 2^512 := by
  have h := Nat.mul_le_mul ha hb
  have i := Nat.mul_le_mul ha ha
  have j := Nat.mul_le_mul hb hb
  omega

-- The scale adjustment in Value::sqrt at precision 77 leaves at least
-- 78 root digits and fits the expanded radicand in U1024. The result
-- and the square used to detect a tail both fit their destinations.
set_option exponentiation.threshold 1024 in
set_option maxRecDepth 4096 in
theorem root_shift (m digits odd : Nat)
    (hd : 1 ≤ digits) (hu : digits ≤ 155) (ho : odd ≤ 1)
    (lo : 10^(digits-1) ≤ m) (up : m < 10^digits) :
    let s := 78 - (digits+odd+1)/2
    let n := m*10^(2*s+odd)
    10^154 ≤ n ∧ n < 10^156 ∧ n < 2^1024 ∧
    ∀ r : Nat, r*r ≤ n → n < (r+1)*(r+1) → 10^77 ≤ r ∧ r < 2^512 ∧ r*r < 2^1024 := by
  let s := 78 - (digits+odd+1)/2
  let n := m*10^(2*s+odd)
  have low : 10^154 ≤ n := by
    apply Nat.le_trans _ (Nat.mul_le_mul_right (10^(2*s+odd)) lo)
    rw [← Nat.pow_add]
    exact Nat.pow_le_pow_right (by decide) (by unfold s; omega)
  have high : n < 10^156 := by
    apply Nat.lt_of_lt_of_le (Nat.mul_lt_mul_of_pos_right up
      (Nat.pow_pos (by decide : 0 < 10) : 0 < 10^(2*s+odd)))
    rw [← Nat.pow_add]
    exact Nat.pow_le_pow_right (by decide) (by unfold s; omega)
  have fit := Nat.lt_trans high (by decide +kernel : 10^156 < 2^1024)
  refine ⟨low, high, fit, ?_⟩
  intro r hr hs
  refine ⟨?_, ?_, Nat.lt_of_le_of_lt hr fit⟩
  · apply Nat.le_of_not_gt
    intro h
    have le : r+1 ≤ 10^77 := by omega
    have smaller := Nat.mul_le_mul le le
    rw [← Nat.pow_add] at smaller
    exact Nat.not_lt_of_ge (Nat.le_trans smaller low) hs
  · apply Nat.lt_of_not_ge
    intro h
    have larger := Nat.mul_le_mul h h
    rw [← Nat.pow_add] at larger
    exact Nat.not_lt_of_ge (Nat.le_trans larger hr) fit

end Decimal.FixedWidths
