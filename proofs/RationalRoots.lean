import Std

namespace Decimal.RationalRoots

-- Componentwise recovery is a certificate for the returned fraction.
theorem restore (a b x y k : Nat) (ha : x^k = a) (hb : y^k = b) :
    x^k*b = a*y^k := by rw [ha,hb]

-- No normalization is necessary after taking an exact positive-degree root.
theorem coprime (x y k : Nat) (h : Nat.gcd (x^(k+1)) (y^(k+1)) = 1) :
    Nat.gcd x y = 1 := by
  have hx : Nat.gcd x y ∣ x^(k+1) := by
    rw [Nat.pow_succ]
    exact Nat.dvd_trans (Nat.gcd_dvd_left _ _) (Nat.dvd_mul_left _ _)
  have hy : Nat.gcd x y ∣ y^(k+1) := by
    rw [Nat.pow_succ]
    exact Nat.dvd_trans (Nat.gcd_dvd_right _ _) (Nat.dvd_mul_left _ _)
  have hd := Nat.dvd_gcd hx hy
  rw [h] at hd
  exact Nat.eq_one_of_dvd_one hd

-- Fractional remainders stay in lowest terms.
theorem fract (a b : Nat) (h : Nat.gcd a b = 1) : Nat.gcd (a%b) b = 1 := by
  rw [← Nat.gcd_rec, Nat.gcd_comm, h]

end Decimal.RationalRoots
