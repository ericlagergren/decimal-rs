import Std

namespace Decimal.BidCrossing

-- In 416 bits the low six limbs hold 384 bits. The short form stores
-- one exponent bit below the limb boundary and the steered form three.
theorem crossing (e c k j : Nat) (hc : c < 2^k) :
    let raw := e * 2^k + c
    raw / 2^(k+j) = e / 2^j ∧
    (raw % 2^(k+j)) / 2^k = e % 2^j ∧ raw % 2^k = c := by
  dsimp
  have pos : 0 < 2^k := Nat.pow_pos (by decide)
  have div : (e * 2^k + c) / 2^k = e := by
    rw [Nat.add_comm, Nat.add_mul_div_right _ _ pos, Nat.div_eq_of_lt hc, Nat.zero_add]
  rw [Nat.pow_add, ← Nat.div_div_eq_div_mul, div, Nat.mod_mul_right_div_self, div,
      Nat.add_comm, Nat.add_mul_mod_self_right, Nat.mod_eq_of_lt hc]
  exact ⟨rfl, rfl, rfl⟩

-- Every steered coefficient is noncanonical at this width.
set_option exponentiation.threshold 512 in
theorem steering (tail : Nat) : 10^115 ≤ 2^383 + tail :=
  Nat.le_trans (by decide : 10^115 ≤ 2^383) (Nat.le_add_right _ _)

end Decimal.BidCrossing
