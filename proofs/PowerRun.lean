import Std

namespace Decimal.PowerRun

-- Arithmetic model of possible_run, with fuel counting pairs of blocks.
-- Inputs are the coefficient and its decimal digit count.
private def uniform (x : Nat) := x = 0 ∨ x = 99999999

private def scan : Nat → Nat → Nat → Prop
  | 0, _, _ => False
  | fuel + 1, x, len =>
    let pair := x % (10^8 * 10^8)
    8 ≤ len ∧ (uniform (pair % 10^8) ∨
      (16 ≤ len ∧ uniform (pair / 10^8)) ∨
      scan fuel (x / (10^8 * 10^8)) (len - 16))

-- Each iteration checks the next two complete eight-digit blocks.
private theorem visits (fuel x len k : Nat)
    (enough : k < 2*fuel) (full : 8*k + 8 ≤ len)
    (hit : uniform (x / 10^(8*k) % 10^8)) : scan fuel x len := by
  induction fuel generalizing x len k with
  | zero => omega
  | succ fuel ih =>
    rw [scan]
    refine ⟨by omega, ?_⟩
    match k with
    | 0 =>
      left
      rw [Nat.mod_mod_of_dvd _ (Nat.dvd_mul_right _ _)]
      simpa using hit
    | 1 =>
      right; left
      refine ⟨by omega, ?_⟩
      rw [Nat.mod_mul_right_div_self]
      simpa using hit
    | k+2 =>
      right; right
      apply ih _ _ k (by omega) (by omega)
      rw [Nat.div_div_eq_div_mul, ← Nat.pow_add, ← Nat.pow_add,
          show 8 + 8 + 8*k = 8*(k+2) by omega]
      exact hit

-- A nonzero offset less than a block unit leaves an all-zero block
-- above the boundary and borrows through that block below it.
private theorem adjacent (x d a u : Nat) (hd : 0 < d) (small : d < u)
    (near : x = a * 10^8 * u + d ∨ x + d = a * 10^8 * u) :
    uniform (x / u % 10^8) := by
  rcases near with h | h
  · left
    rw [show x / u = a * 10^8 from Nat.div_eq_of_lt_le (by omega)
      (by rw [Nat.add_mul, Nat.one_mul]; omega), Nat.mul_mod_left]
  · have ha : 0 < a := by
      cases a with
      | zero => simp at h; omega
      | succ a => omega
    right
    have e : a * 10^8 - 1 = (a-1) * 10^8 + 99999999 := by omega
    have r : x / u = a * 10^8 - 1 := by
      apply Nat.div_eq_of_lt_le
      · rw [Nat.sub_mul, Nat.one_mul]
        omega
      · rw [show a * 10^8 - 1 + 1 = a * 10^8 by omega]
        omega
    rw [r, e, Nat.mul_comm (a-1), Nat.mul_add_mod]

-- Every distance accepted by the old search has at most drop-16
-- digits. The highest complete aligned block inside that run is k.
theorem noFalseNegative (x len drop s d : Nat)
    (width : drop ≤ len) (room : 16 < drop)
    (hd : 0 < d) (small : d < 10^(drop-16))
    (near : x = s * 10^drop + d ∨ x + d = s * 10^drop) :
    scan ((len+15)/16) x len := by
  let k := drop / 8 - 1
  have full : 8*k + 8 ≤ drop := by unfold k; omega
  have start : drop - 16 ≤ 8*k := by unfold k; omega
  apply visits _ _ _ k (by omega) (by omega)
  apply adjacent x d (s * 10^(drop - (8*k+8))) _ hd
    (Nat.lt_of_lt_of_le small (Nat.pow_le_pow_right (by decide) start))
  rw [Nat.mul_assoc s, Nat.mul_assoc s, ← Nat.pow_add, ← Nat.pow_add,
      show drop - (8*k+8) + 8 + 8*k = drop by omega]
  exact near

-- Skipping the full-length cut always tries the next decade. If that
-- cut rounded down to zero, the new distance cannot pass the run test.
theorem fullLength (x len : Nat) (h : 16 < len) (lower : 2*x < 10^len) :
    10^(len-16) ≤ 10^len - x := by
  have e : 10^len = 10^(len-16) * 10^16 := by
    rw [← Nat.pow_add, Nat.sub_add_cancel (by omega)]
  omega

-- Strict bounds in units of 10^(-67) for the dense benchmark control.
theorem denseFifthPower :
    let m := 3141592653589793238462643383279502884197169399375105820974944592307816
    let q := 3060196847852814532627413100434356064803007066280749905534924436862347
    10^69 ≤ q ∧ q+1 < 10^70 ∧
      q * 10^278 < m^5 ∧ m^5 < (q+1) * 10^278 := by decide +kernel

end Decimal.PowerRun
