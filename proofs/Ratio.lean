import Std

namespace Decimal.Ratio

theorem factor_left {a g x : Nat} (h : Nat.gcd a (g*x) = 1) : Nat.gcd a x = 1 :=
  Nat.eq_one_of_dvd_one (h ▸ Nat.gcd_dvd_gcd_mul_left_right a x g)

theorem comm {a b : Nat} (h : Nat.gcd a b = 1) : Nat.gcd b a = 1 := by
  rw [Nat.gcd_comm, h]

-- Two numbers coprime to a third have a coprime product.
theorem product {a b c : Nat} (h : Nat.gcd a c = 1) (k : Nat.gcd b c = 1) :
    Nat.gcd (a*b) c = 1 := by
  rw [Nat.gcd_mul_right_left_of_gcd_eq_one h, k]

-- Only the common factor g of the denominators g*x and g*y can cancel.
theorem common {t g x y : Nat} (hx : Nat.gcd t x = 1) (hy : Nat.gcd t y = 1) :
    Nat.gcd t (g*(x*y)) = Nat.gcd t g := by
  rw [Nat.gcd_mul_left_right_of_gcd_eq_one (comm (product (comm hx) (comm hy)))]

-- a/(g*x) + c/(g*y) = (a*y+c*x)/(g*x*y).
theorem sum {a c g x y : Nat} (ha : Nat.gcd a (g*x) = 1)
    (hc : Nat.gcd c (g*y) = 1) (h : Nat.gcd x y = 1) :
    Nat.gcd (a*y+c*x) (g*(x*y)) = Nat.gcd (a*y+c*x) g := by
  apply common
  · rw [Nat.gcd_add_mul_right_left]
    exact product (factor_left ha) (comm h)
  · rw [Nat.gcd_mul_right_add_left]
    exact product (factor_left hc) h

-- The magnitude t of a difference satisfies t + c*x = a*y.
theorem difference {a c g x y t : Nat} (ha : Nat.gcd a (g*x) = 1)
    (hc : Nat.gcd c (g*y) = 1) (h : Nat.gcd x y = 1) (e : t+c*x = a*y) :
    Nat.gcd t (g*(x*y)) = Nat.gcd t g := by
  apply common
  · rw [← Nat.gcd_add_mul_right_left x t c, e]
    exact product (factor_left ha) (comm h)
  · apply Nat.eq_one_of_dvd_one
    rw [← product (factor_left hc) h]
    apply Nat.dvd_gcd _ (Nat.gcd_dvd_right t y)
    apply (Nat.dvd_add_iff_right (Nat.gcd_dvd_left t y)).mpr
    rw [e]
    exact Nat.dvd_mul_left_of_dvd (Nat.gcd_dvd_right t y) a

-- After canceling a with d and c with b, a*c/(b*d) is in lowest terms.
theorem times {a b c d : Nat} (hab : Nat.gcd a b = 1) (hcd : Nat.gcd c d = 1)
    (had : Nat.gcd a d = 1) (hcb : Nat.gcd c b = 1) :
    Nat.gcd (a*c) (b*d) = 1 :=
  product (comm (product (comm hab) (comm had)))
    (comm (product (comm hcb) (comm hcd)))

-- Lowest terms are unique. A result that does not fit has no other form.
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

-- Each product of the sum stays below 2^255, so the sum fits 256 bits.
theorem width (a y c x : Nat) (ha : a ≤ 2^127) (hy : y < 2^128)
    (hc : c ≤ 2^127) (hx : x < 2^128) : a*y+c*x < 2^256 := by
  have p := Nat.mul_le_mul ha (show y ≤ 2^128-1 by omega)
  have q := Nat.mul_le_mul hc (show x ≤ 2^128-1 by omega)
  omega

-- One step of the long division. The high half of the scaled remainder
-- stays below the divisor.
theorem step (n d q r t : Nat) (h : n = d*q+r) :
    n*t = d*(q*t+r*t/d) + r*t%d := by
  rw [h, Nat.mul_add, Nat.add_assoc, Nat.div_add_mod, Nat.add_mul, Nat.mul_assoc]

theorem high (r d t w : Nat) (hr : r < d) (ht : t ≤ w) (hw : 0 < w) :
    r*t/w < d := by
  apply (Nat.div_lt_iff_lt_mul hw).mpr
  exact Nat.lt_of_le_of_lt (Nat.mul_le_mul_left r ht) (Nat.mul_lt_mul_of_pos_right hr hw)

-- Shift a numerator of i+1 digits by k = p + j - i over a denominator of
-- j digits. The quotient has at least p+1 digits.
theorem digits (n d i j k p : Nat) (hd : 0 < d) (hn : 10^i ≤ n)
    (hj : d < 10^j) (h : i+k = p+j) : 10^p ≤ n*10^k/d := by
  apply (Nat.le_div_iff_mul_le hd).mpr
  calc
    10^p*d ≤ 10^p*10^j := Nat.mul_le_mul_left _ (Nat.le_of_lt hj)
    _ = 10^i*10^k := by rw [← Nat.pow_add, ← Nat.pow_add, h]
    _ ≤ n*10^k := Nat.mul_le_mul_right _ hn

end Decimal.Ratio
