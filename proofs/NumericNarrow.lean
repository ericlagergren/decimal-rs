import Std

namespace Decimal.NumericNarrow

-- The decimal precision bound is strict and symmetric. For every P
-- in each tier even the sum of two maximal magnitudes fits.
theorem narrow32 (p : Nat) (hp : p ≤ 9) (x y : Int)
    (hx : -((10^p : Nat) : Int) < x ∧ x < ((10^p : Nat) : Int))
    (hy : -((10^p : Nat) : Int) < y ∧ y < ((10^p : Nat) : Int)) :
    -2^31 < x+y ∧ x+y < 2^31 ∧ -2^31 < x-y ∧ x-y < 2^31 := by
  have h : (10 : Nat)^p ≤ 10^9 := Nat.pow_le_pow_right (by decide) hp
  omega

theorem narrow64 (p : Nat) (hp : p ≤ 18) (x y : Int)
    (hx : -((10^p : Nat) : Int) < x ∧ x < ((10^p : Nat) : Int))
    (hy : -((10^p : Nat) : Int) < y ∧ y < ((10^p : Nat) : Int)) :
    -2^63 < x+y ∧ x+y < 2^63 ∧ -2^63 < x-y ∧ x-y < 2^63 := by
  have h : (10 : Nat)^p ≤ 10^18 := Nat.pow_le_pow_right (by decide) hp
  omega

-- A coefficient passing the magnitude test fits a signed field with
-- half-range H. Model packing the low bytes and sign-extending on read.
theorem pack (x limit h : Int) (fits : limit ≤ h)
    (ok : -limit < x ∧ x < limit) :
    (if (if x < 0 then x + 2*h else x) ≥ h then
       (if x < 0 then x + 2*h else x) - 2*h
     else (if x < 0 then x + 2*h else x)) = x := by
  by_cases neg : x < 0
  · have large : x + 2*h ≥ h := by omega
    simp only [if_pos neg, if_pos large] <;> omega
  · have small : ¬ x ≥ h := by omega
    simp only [if_neg neg, if_neg small]

theorem magnitude (x limit : Int) :
    (if x < 0 then -x else x) < limit ↔ -limit < x ∧ x < limit := by
  split <;> omega

end Decimal.NumericNarrow
