import Std

namespace Decimal.RationalRounding

-- Scaling a proper remainder by at most the radix of one half keeps the
-- high half of the product below the divisor, as long division requires.
theorem high (r d t w : Nat) (hr : r < d) (ht : t ≤ w) (hw : 0 < w) :
    r*t/w < d := by
  apply (Nat.div_lt_iff_lt_mul hw).mpr
  exact Nat.lt_of_le_of_lt (Nat.mul_le_mul_left r ht) (Nat.mul_lt_mul_of_pos_right hr hw)

-- The two block sizes fit one half.
theorem blocks : 10^38 ≤ 2^128 ∧ 10^76 ≤ 2^256 := by decide +kernel

-- Shift a numerator of i+1 digits by k = p + j - i over a denominator of
-- j digits. The quotient has at least p+1 digits.
theorem digits (n d i j k p : Nat) (hd : 0 < d) (hn : 10^i ≤ n)
    (hj : d < 10^j) (h : i+k = p+j) : 10^p ≤ n*10^k/d := by
  apply (Nat.le_div_iff_mul_le hd).mpr
  calc
    10^p*d ≤ 10^p*10^j := Nat.mul_le_mul_left _ (Nat.le_of_lt hj)
    _ = 10^i*10^k := by rw [← Nat.pow_add, ← Nat.pow_add, h]
    _ ≤ n*10^k := Nat.mul_le_mul_right _ hn

-- It also stays below 10^(p+2), so 78 requested digits fit the workspace.
theorem capacity (n d i j k p : Nat) (hd : 0 < d) (hn : n < 10^(i+1))
    (hj : 10^j ≤ d*10) (h : i+k = p+j) : n*10^k/d < 10^(p+2) := by
  apply (Nat.div_lt_iff_lt_mul hd).mpr
  have a : n*10^k < 10^(i+1)*10^k :=
    Nat.mul_lt_mul_of_pos_right hn (Nat.pow_pos (by decide))
  have b : 10^(i+1)*10^k = 10^(p+1)*10^j := by
    rw [← Nat.pow_add, ← Nat.pow_add]
    congr 1
    omega
  have c : 10^(p+1)*10^j ≤ 10^(p+1)*(d*10) := Nat.mul_le_mul_left _ hj
  rw [show 10^(p+2) = 10^(p+1)*10 from rfl, Nat.mul_assoc, Nat.mul_comm 10 d]
  exact Nat.lt_of_lt_of_le (b ▸ a) c

theorem workspace : 10^79 < 2^512 := by decide +kernel

-- Equal values in lowest terms have equal numerators, and so equal
-- denominators. Unequal denominators need no equality test.
theorem unique {n d m e : Nat} (h : Nat.gcd n d = 1) (k : Nat.gcd m e = 1)
    (q : n*e = m*d) : n = m := by
  apply Nat.dvd_antisymm
  · have : n ∣ Nat.gcd n d * m :=
      Nat.dvd_gcd_mul_iff_dvd_mul.mpr
        (by rw [Nat.mul_comm d m, ← q]; exact Nat.dvd_mul_right n e)
    rwa [h, Nat.one_mul] at this
  · have : m ∣ Nat.gcd m e * n :=
      Nat.dvd_gcd_mul_iff_dvd_mul.mpr
        (by rw [Nat.mul_comm e n, q]; exact Nat.dvd_mul_right m d)
    rwa [k, Nat.one_mul] at this

-- Both cross products of 64-bit components fit a signed 128-bit integer.
theorem word (n d : Nat) (hn : n ≤ 2^63) (hd : d ≤ 2^64-1) : n*d < 2^127 :=
  Nat.lt_of_le_of_lt (Nat.mul_le_mul hn hd) (by decide +kernel)

end Decimal.RationalRounding
