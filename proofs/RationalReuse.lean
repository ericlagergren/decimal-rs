import Std

namespace Decimal.RationalReuse

-- For equal denominators, the signed numerator can be accumulated
-- before reduction. A negative second term covers subtraction.
theorem same (a c d n f g : Int) (hn : a+c = n*g) (hd : d = f*g) :
    n*(d*d) = (a*d+c*d)*f := by
  rw [← Int.add_mul, hn, hd]
  ac_rfl

theorem borrowed (a b : Nat) (h : Nat.gcd a b = 1) :
    a / Nat.gcd a b = a ∧ b / Nat.gcd a b = b := by simp [h]

theorem signFlip (a b : Nat) (h : a < b) :
    -((b-a : Nat) : Int) = (a : Int) - b := by omega

end Decimal.RationalReuse
