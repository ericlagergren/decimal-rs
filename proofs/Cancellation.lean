import Std

namespace Decimal.Cancellation

-- Each Euclidean iteration preserves the gcd and decreases the second operand.
theorem step (a b : Nat) (hb : 0 < b) :
    Nat.gcd b (a % b) = Nat.gcd a b ∧ a % b < b := by
  exact ⟨by rw [Nat.gcd_comm b, ← Nat.gcd_rec, Nat.gcd_comm b], Nat.mod_lt _ hb⟩

-- Division by the gcd is exact on both sides and leaves coprime cofactors.
theorem cancel (a b : Nat) (hb : 0 < b) :
    let g := Nat.gcd a b
    a/g*g = a ∧ b/g*g = b ∧ Nat.gcd (a/g) (b/g) = 1 := by
  have l := Nat.gcd_dvd_left a b
  have r := Nat.gcd_dvd_right a b
  exact ⟨Nat.div_mul_cancel l, Nat.div_mul_cancel r,
    (Nat.gcd_div l r).trans (Nat.div_self (Nat.gcd_pos_of_pos_right a hb))⟩

end Decimal.Cancellation
