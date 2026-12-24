import Std

namespace Decimal.RationalCoprime

-- After cross-cancellation the diagonal pairs are coprime. The other
-- pairs inherit coprimality from the inputs because they are divisors.
theorem product (a b c d : Nat) (ab : Nat.gcd a b = 1)
    (ad : Nat.gcd a d = 1) (cb : Nat.gcd c b = 1)
    (cd : Nat.gcd c d = 1) : Nat.gcd (a*c) (b*d) = 1 := by
  have ha : Nat.gcd a (b*d) = 1 :=
    (Nat.gcd_mul_right_right_of_gcd_eq_one ab).trans ad
  have hc : Nat.gcd c (b*d) = 1 :=
    (Nat.gcd_mul_right_right_of_gcd_eq_one cb).trans cd
  rw [Nat.gcd_comm, Nat.gcd_mul_right_right_of_gcd_eq_one ((Nat.gcd_comm _ _).trans ha),
      Nat.gcd_comm, hc]

-- Henrici addition can only cancel factors from g.
theorem sum (a b c d g : Nat) (ba : Nat.gcd b a = 1)
    (dc : Nat.gcd d c = 1) (bd : Nat.gcd b d = 1) :
    Nat.gcd (a*d + c*b) (b*(d*g)) = Nat.gcd (a*d + c*b) g := by
  have h : Nat.gcd (a*d+c*b) b = 1 := by
    rw [Nat.gcd_comm, Nat.gcd_add_mul_right_right,
      Nat.gcd_mul_right_right_of_gcd_eq_one ba, bd]
  have k : Nat.gcd (a*d+c*b) d = 1 := by
    rw [Nat.gcd_comm, Nat.gcd_mul_right_add_right,
      Nat.gcd_mul_right_right_of_gcd_eq_one dc, Nat.gcd_comm, bd]
  rw [Nat.gcd_mul_right_right_of_gcd_eq_one h, Nat.gcd_mul_right_right_of_gcd_eq_one k]

end Decimal.RationalCoprime
