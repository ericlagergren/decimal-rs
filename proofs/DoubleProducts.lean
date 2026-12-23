import Std

namespace Decimal.DoubleProducts

-- A raw Fixed256 input may have magnitude 2^255. Both products have
-- the same exponent, so their sum needs no alignment shift.
theorem capacity (a b c d : Nat)
    (ha : a ≤ 2^255) (hb : b ≤ 2^255) (hc : c ≤ 2^255) (hd : d ≤ 2^255) :
    a*b + c*d < 2^512 := by
  have h := Nat.add_le_add (Nat.mul_le_mul ha hb) (Nat.mul_le_mul hc hd)
  exact Nat.lt_of_le_of_lt h (by decide +kernel)

def signed (neg : Bool) (m : Nat) : Int := if neg then -(m:Int) else m

-- The second product already incorporates the operation's subtract bit.
theorem combine (x y : Nat) (left right : Bool) :
    (if left = right then signed left (x+y)
     else if x ≥ y then signed left (x-y) else signed right (y-x)) =
    signed left x + signed right y := by
  cases left <;> cases right <;> simp [signed] <;> (try split) <;> omega

-- Magnitudes are unsigned. Include negative zero in the equality branch.
theorem compare (x y : Int) (neg : Bool) (m : Nat)
    (he : x-y = signed neg m) :
    (m = 0 ↔ x = y) ∧ (m ≠ 0 ∧ neg = true ↔ x < y) := by
  cases neg <;> simp [signed] at * <;> omega

end Decimal.DoubleProducts

namespace Decimal.DoubleProducts

-- Each step of the four-limb product appends the next base-2^64 digit.
theorem appendDigit (x upper digit : Nat) :
    (x * upper) * 2^64 + x * digit = x * (upper * 2^64 + digit) := by
  rw [Nat.mul_add, Nat.mul_assoc]

-- Two 157-position magnitudes fit in nine words. When the ninth word
-- is nonzero the four-place cut retains at least 151 significant digits.
theorem alignment (x y : Nat) (hx : x < 10^157) (hy : y < 10^157) :
    x+y < 2^576 ∧ (2^512 ≤ x+y →
      10^150 ≤ (x+y)/10000 ∧ (x+y)/10000 < 2^512) := by
  omega

end Decimal.DoubleProducts
