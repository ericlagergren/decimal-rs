import Std

namespace Decimal.RationalMatchedCrosses

-- After reciprocal selection a/b and c/d are unsigned magnitudes.
-- A matched pair equals a positive denominator. Cross multiplication
-- certifies the single surviving quotient after its own cancellation.
theorem first (b c d x y : Nat) (h : c*y = x*b) :
    (d*c)*y = x*(b*d) := by
  rw [Nat.mul_assoc, h, Nat.mul_comm d, Nat.mul_assoc]

theorem second (a b d x y : Nat) (h : a*y = x*d) :
    (a*b)*y = x*(b*d) := by
  rw [Nat.mul_right_comm a, h, Nat.mul_assoc, Nat.mul_comm d b]

theorem unit (b d : Nat) (hb : 0 < b) (hd : 0 < d) :
    d*b = b*d ∧ 0 < b*d ∧ Nat.gcd 1 1 = 1 :=
  ⟨Nat.mul_comm _ _, Nat.mul_pos hb hd, by decide⟩

theorem signs (s t : Bool) :
    (if s then (-1 : Int) else 1) * (if t then -1 else 1) =
        (if s ^^ t then -1 else 1) := by
  cases s <;> cases t <;> decide

end Decimal.RationalMatchedCrosses
