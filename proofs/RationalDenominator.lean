import Std
namespace Decimal.RationalDenominator

-- After removing i twos and j fives, append the remaining k and l.
theorem value (n i j k l s : Nat) (hs : i+k=s) (ht : j+l=s) :
    (n*(2^i*5^j)) * (2^k*5^l) = n*10^s := by
  have h : 10^s = 2^(i+k) * 5^(j+l) := by
    rw [hs,ht,← Nat.mul_pow]
  rw [h,Nat.pow_add,Nat.pow_add]
  ac_rfl

theorem strip (n p k : Nat) (h : k=0 ∨ Nat.gcd n p=1) :
    Nat.gcd n (p^k)=1 := by
  rcases h with h | h
  · simp [h]
  induction k with
  | zero => simp
  | succ k ih =>
    rw [Nat.pow_succ',Nat.gcd_mul_right_right_of_gcd_eq_one h,ih]

theorem reduced (n a b : Nat) (ha : a=0 ∨ Nat.gcd n 2=1)
    (hb : b=0 ∨ Nat.gcd n 5=1) : Nat.gcd n (2^a*5^b)=1 := by
  rw [Nat.gcd_mul_right_right_of_gcd_eq_one (strip n 2 a ha),strip n 5 b hb]

theorem compact : 10^38 < (2:Nat)^128 ∧ 5^27 < (2:Nat)^64 := by decide +kernel

end Decimal.RationalDenominator
