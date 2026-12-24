import Std

namespace Decimal.RuntimeProduct

-- Represent each signed decimal scale by a numerator shift and a
-- denominator shift. Equality after cross multiplication works for
-- negative scales too, without division or any rounding assumption.
theorem scale (a b : Int) :
    (-(a+b)).toNat + a.toNat + b.toNat =
    (-a).toNat + (-b).toNat + (a+b).toNat := by omega

theorem product (x y : Int) (a b : Int) :
    x*y * 10^((-(a+b)).toNat + a.toNat + b.toNat) =
    x*y * 10^((-a).toNat + (-b).toNat + (a+b).toNat) := by
  rw [scale]

-- A representable exact coefficient loses no digits at its preferred scale.
theorem fits (n bits : Nat) (negative : Bool) :
    (if negative then n ≤ 2^bits else n < 2^bits) ↔
    let z := if negative then -(n:Int) else (n:Int);
    -((2^bits:Nat):Int) ≤ z ∧ z < (2^bits:Nat) := by
  have := Nat.pow_pos (n:=bits) (by decide : 0 < 2)
  cases negative <;> simp only [Bool.false_eq_true, ↓reduceIte] <;> omega

end Decimal.RuntimeProduct
