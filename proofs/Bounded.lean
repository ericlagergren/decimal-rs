import Std

/- Natural-number model of src/bounded.rs. No dependence on machine-word
   division, floating-point logarithms, or a particular rounding mode. -/
namespace Decimal.Bounded

-- This is the estimate in digits for a nonzero coefficient whose top
-- set bit is i. Each binary interval crosses at most one threshold.
def estimate (i : Nat) := i * 1233 / 4096

set_option maxRecDepth 4096 in
set_option maxHeartbeats 4000000 in
private theorem buckets : ∀ i : Fin 512,
    10 ^ estimate i.val ≤ 2 ^ i.val ∧
    2 ^ (i.val + 1) ≤ 10 ^ (estimate i.val + 2) ∧
    10 ^ (estimate i.val + 1) < 2 ^ 512 := by
  decide +kernel

theorem digits (m i : Nat) (hi : i < 512) (lo : 2 ^ i ≤ m) (up : m < 2 ^ (i+1)) :
    let k := estimate i
    let n := k + 1 + if m ≥ 10 ^ (k+1) then 1 else 0
    10 ^ (n-1) ≤ m ∧ m < 10 ^ n ∧ 10 ^ (k+1) < 2 ^ 512 := by
  have ⟨a, b, c⟩ := buckets ⟨i, hi⟩
  dsimp only at *
  split
  · exact ⟨by assumption, Nat.lt_of_lt_of_le up b, c⟩
  · exact ⟨Nat.le_trans a lo, Nat.lt_of_not_ge (by assumption), c⟩

-- Number of discarded digits in the decimal128 product shortcut.
-- The wide product and power-table certificates supply exact thresholds.
def productCut (m i : Nat) :=
  if 10^33 * 10^33 ≤ m then
    33 + if 10^34 * 10^33 ≤ m then 1 else 0
  else
    let k := estimate i - 33
    k + if 10^34 * 10^k ≤ m then 1 else 0

theorem product_cut (m i : Nat) (hi : i < 256) (lo : 2^i ≤ m) (up : m < 2^(i+1))
    (min : 10^34 ≤ m) (max : m < 10^68) :
    let k := productCut m i
    1 ≤ k ∧ k ≤ 34 ∧ 10^(33+k) ≤ m ∧ m < 10^(34+k) := by
  dsimp only [productCut]
  split
  · split <;> omega
  · rename_i short
    have ⟨a,b,_⟩ := buckets ⟨i, by omega⟩
    dsimp only at a b
    have low : 33 ≤ estimate i := by
      apply Nat.le_of_not_gt
      intro h
      have : 10^(estimate i + 2) ≤ 10^34 := Nat.pow_le_pow_right (by decide) (show estimate i + 2 ≤ 34 by omega)
      omega
    have high : estimate i < 66 := by
      apply Nat.lt_of_not_ge
      intro h
      have : 10^66 ≤ 10^(estimate i) := Nat.pow_le_pow_right (by decide) h
      omega
    rw [← Nat.pow_add, show 34 + (estimate i - 33) = estimate i + 1 by omega]
    split
    · rw [show 33 + (estimate i - 33 + 1) = estimate i + 1 by omega,
          show 34 + (estimate i - 33 + 1) = estimate i + 2 by omega]
      omega
    · rw [show 33 + (estimate i - 33 + 0) = estimate i by omega,
          show 34 + (estimate i - 33 + 0) = estimate i + 1 by omega]
      rename_i below
      have : estimate i ≠ 33 := by
        intro h
        apply below
        rw [h]
        exact min
      omega

-- Case n > 154. Including an arbitrary positive sub-unit tail cannot
-- reach half a unit at the new quantum, even with all 512 bits set.
theorem beyond_capacity (m n t b : Nat) (hm : m < 2 ^ 512)
    (hn : 155 ≤ n) (ht : t < b) :
    2 * (m*b + t) < 10 ^ n * b := by
  have gap : 2 * (m+1) ≤ 10 ^ n := by
    have h : 2 * 2 ^ 512 ≤ 10 ^ 155 := by decide +kernel
    exact Nat.le_trans (by omega : 2 * (m+1) ≤ 10 ^ 155)
      (Nat.pow_le_pow_right (by decide) hn)
  have bound := Nat.mul_le_mul_right b gap
  rw [Nat.mul_assoc, Nat.add_mul, Nat.one_mul] at bound
  omega

-- An implicit tail t/b is represented by just one bit. For every even
-- divisor d = 2*h the quotient, exactness and all three midpoint outcomes
-- agree with those computed directly on the expanded rational.
theorem cut (m h t b : Nat) (hh : 0 < h) (ht : t < b) :
    let d := 2*h
    let r := m % d
    let full := (m*b + t) % (d*b)
    (m*b + t) / (d*b) = m / d ∧
    (full ≠ 0 ↔ r ≠ 0 ∨ t ≠ 0) ∧
    (2*full < d*b ↔ r < h) ∧
    (2*full = d*b ↔ r = h ∧ t = 0) ∧
    (2*full > d*b ↔ r > h ∨ (r = h ∧ t ≠ 0)) := by
  let d := 2*h
  let r := m % d
  have hb : 0 < b := by omega
  have hd : 0 < d := by unfold d; omega
  have hr : r < d := Nat.mod_lt _ hd
  have small : r*b+t < d*b := by
    have u := Nat.mul_le_mul_right b (show r+1 ≤ d from hr)
    rw [Nat.add_mul, Nat.one_mul] at u
    omega
  have decomp : m*b+t = d*b*(m/d) + (r*b+t) := by
    rw [Nat.mul_right_comm d b, ← Nat.add_assoc, ← Nat.add_mul]
    unfold r
    rw [Nat.div_add_mod]
  dsimp only
  rw [decomp, Nat.mul_add_div (Nat.mul_pos hd hb), Nat.div_eq_of_lt small,
      Nat.mul_add_mod, Nat.mod_eq_of_lt small, Nat.add_zero]
  have nz : r*b = 0 ↔ r = 0 := by simp [Nat.mul_eq_zero, Nat.ne_of_gt hb]
  refine ⟨rfl, ?_⟩
  change (r*b+t ≠ 0 ↔ r ≠ 0 ∨ t ≠ 0) ∧
    (2*(r*b+t) < 2*h*b ↔ r < h) ∧
    (2*(r*b+t) = 2*h*b ↔ r = h ∧ t = 0) ∧
    (2*(r*b+t) > 2*h*b ↔ r > h ∨ (r = h ∧ t ≠ 0))
  rw [Nat.mul_assoc 2 h]
  rcases Nat.lt_trichotomy r h with lt | eq | gt
  · have u := Nat.mul_le_mul_right b (show r+1 ≤ h from lt)
    rw [Nat.add_mul, Nat.one_mul] at u
    omega
  · rw [eq] at nz ⊢
    omega
  · have u := Nat.mul_lt_mul_of_pos_right gt hb
    omega

-- checked_div for signed fixed-point types, including the most negative
-- i128. At scale 77 even rounding toward zero cannot produce a valid
-- magnitude. For smaller scales the scaled dividend needs at most 380 bits.
theorem fixed_division (a b s : Nat) (ha : 0 < a) (ua : a ≤ 2 ^ 127)
    (hb : 0 < b) (ub : b ≤ 2 ^ 127) :
    (77 ≤ s → 2 ^ 127 < a * 10 ^ s / b) ∧
    (s < 77 → a * 10 ^ s < 2 ^ 380) := by
  constructor
  · intro hs
    apply (Nat.le_div_iff_mul_le hb).mpr
    calc
      (2 ^ 127 + 1) * b ≤ (2 ^ 127 + 1) * 2 ^ 127 := Nat.mul_le_mul_left _ ub
      _ ≤ 1 * 10 ^ 77 := by decide +kernel
      _ ≤ a * 10 ^ s := Nat.mul_le_mul ha (Nat.pow_le_pow_right (by decide) hs)
  · intro hs
    calc
      a * 10 ^ s ≤ 2 ^ 127 * 10 ^ 76 :=
        Nat.mul_le_mul ua (Nat.pow_le_pow_right (by decide) (by omega))
      _ < 2 ^ 380 := by decide +kernel

-- Value::quotient. For nonzero u128 inputs with known leading decimal
-- positions, shifting the numerator yields at least p+1 digits before
-- stripping exact zeros. The largest current request is atan2 at p=84.
private theorem guard_bounds (a b i j p limit : Nat) (lo : 10 ^ i ≤ a) (up : a < 10 ^ (i+1))
    (hb : 0 < b) (ub : b < 10 ^ (j+1)) (hi : i ≤ limit) (hj : j ≤ limit) (hp : p ≤ 84) :
    let shift := p+1+j-i
    10 ^ p ≤ a * 10 ^ shift / b ∧ a * 10 ^ shift < 10 ^ (limit + 86) := by
  dsimp only
  constructor
  · apply (Nat.le_div_iff_mul_le hb).mpr
    calc
      10 ^ p * b ≤ 10 ^ p * 10 ^ (j+1) := Nat.mul_le_mul_left _ (Nat.le_of_lt ub)
      _ ≤ 10 ^ i * 10 ^ (p+1+j-i) := by
        rw [← Nat.pow_add, ← Nat.pow_add]
        exact Nat.pow_le_pow_right (by decide) (by omega)
      _ ≤ a * 10 ^ (p+1+j-i) := Nat.mul_le_mul_right _ lo
  · calc
      a * 10 ^ (p+1+j-i) < 10 ^ (i+1) * 10 ^ (p+1+j-i) :=
        Nat.mul_lt_mul_of_pos_right up (Nat.pow_pos (by decide))
      _ ≤ 10 ^ (limit + 86) := by
        rw [← Nat.pow_add]
        exact Nat.pow_le_pow_right (by decide) (by omega)

theorem guard_digit (a b i j p : Nat) (lo : 10 ^ i ≤ a) (up : a < 10 ^ (i+1))
    (hb : 0 < b) (ub : b < 10 ^ (j+1)) (hi : i ≤ 38) (hj : j ≤ 38) (hp : p ≤ 84) :
    let shift := p+1+j-i
    10 ^ p ≤ a * 10 ^ shift / b ∧ a * 10 ^ shift < 2 ^ 512 := by
  have ⟨guard, bound⟩ := guard_bounds a b i j p 38 lo up hb ub hi hj hp
  exact ⟨guard, Nat.lt_trans bound (by decide +kernel : 10 ^ (38 + 86) < 2 ^ 512)⟩

-- Value::long_quotient uses U1024 for the scaled dividend and then
-- narrows the integer quotient back to U512. Both conversions are exact.
theorem long_guard (a b i j p : Nat) (lo : 10 ^ i ≤ a) (up : a < 10 ^ (i+1))
    (lb : 10 ^ j ≤ b) (ub : b < 10 ^ (j+1)) (hi : i ≤ 76) (hj : j ≤ 76) (hp : p ≤ 84) :
    let shift := p+1+j-i
    let q := a * 10 ^ shift / b
    10 ^ p ≤ q ∧ a * 10 ^ shift < 2 ^ 1024 ∧ q < 2 ^ 512 := by
  have hb : 0 < b := Nat.lt_of_lt_of_le (Nat.pow_pos (by decide)) lb
  have ⟨guard, bound⟩ := guard_bounds a b i j p 76 lo up hb ub hi hj hp
  refine ⟨guard, Nat.lt_trans bound (by decide +kernel : 10 ^ (76+86) < 2 ^ 1024), ?_⟩
  apply (Nat.div_lt_iff_lt_mul hb).mpr
  calc
    a * 10 ^ (p+1+j-i) < 10 ^ (i+1) * 10 ^ (p+1+j-i) :=
      Nat.mul_lt_mul_of_pos_right up (Nat.pow_pos (by decide))
    _ ≤ 10 ^ 86 * 10 ^ j := by
      rw [← Nat.pow_add, ← Nat.pow_add]
      exact Nat.pow_le_pow_right (by decide) (by omega)
    _ ≤ 2 ^ 512 * b := Nat.mul_le_mul (by decide +kernel) lb

-- At full Fixed256 precision an uncut sticky quotient cannot fit,
-- even at the negative endpoint. An exact product fits before rounding.
theorem fixed256_capacity (a b q : Nat) (ha : a ≤ 2 ^ 255) (hb : b ≤ 2 ^ 255)
    (hq : 10 ^ 77 ≤ q) : a*b < 2 ^ 512 ∧ 2 ^ 255 < q := by
  exact ⟨Nat.lt_of_le_of_lt (Nat.mul_le_mul ha hb) (by decide +kernel),
    Nat.lt_of_lt_of_le (by decide +kernel) hq⟩

-- The power-of-ten divisor in the nontrivial branch fits and is even.
-- The first excluded shift would lose an exact midpoint at 5*10^153
-- if the shortcut were taken one place too soon.
theorem divisor (n : Nat) (lo : 1 ≤ n) (hi : n ≤ 154) :
    10 ^ n < 2 ^ 512 ∧ ∃ h : Nat, 0 < h ∧ 10 ^ n = 2*h := by
  constructor
  · exact Nat.lt_of_le_of_lt (Nat.pow_le_pow_right (by decide) hi)
      (by decide +kernel : 10 ^ 154 < 2 ^ 512)
  · cases n with
    | zero => omega
    | succ k =>
      refine ⟨5 * 10 ^ k, Nat.mul_pos (by decide) (Nat.pow_pos (by decide)), ?_⟩
      rw [Nat.pow_succ]
      omega

-- Value::sum, opposite signs. At the alignment quantum the larger term
-- has 81 digits. The smaller term started with at most 78 and lost at
-- least one. Borrowing one unit leaves an exact, strictly positive tail
-- and at least 80 explicit digits, even in the closest such cancellation.
theorem borrow (a b t d : Nat) (ha : 10 ^ 80 ≤ a) (hb : b < 10 ^ 77)
    (ht : 0 < t) (hd : t < d) :
    let m := a-b-1
    10 ^ 79 ≤ m ∧ 0 < d-t ∧ d-t < d ∧
    m*d + (d-t) + (b*d+t) = a*d := by
  dsimp only
  have split : a = (a-b-1) + 1 + b := by omega
  have eq := congrArg (fun x => x*d) split
  dsimp only at eq
  rw [Nat.add_mul, Nat.add_mul, Nat.one_mul] at eq
  omega

end Decimal.Bounded
