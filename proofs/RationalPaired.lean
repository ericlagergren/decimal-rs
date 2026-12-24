import Std

namespace Decimal.RationalPaired

-- Table generation enumerates every pair of odd words below 128.
theorem lookup (a b : Nat) (ha : a < 128) (hb : b < 128)
    (oa : a % 2 = 1) (ob : b % 2 = 1) :
    let i := (a/2)*64 + b/2
    i < 4096 ∧ Nat.gcd (2*(i/64)+1) (2*(i%64)+1) = Nat.gcd a b := by
  dsimp
  have x : 2*((a/2*64+b/2)/64)+1 = a := by omega
  have y : 2*((a/2*64+b/2)%64)+1 = b := by omega
  rw [x,y]
  exact ⟨by omega, rfl⟩

-- A lane may terminate at any iteration. Each active lane subtracts
-- the smaller odd operand and strips a power of two from the difference.
theorem lane (a b k t : Nat) (h : b ≤ a) (odd : Nat.gcd b 2 = 1)
    (hd : a-b = 2^k*t) : Nat.gcd b t = Nat.gcd b a := by
  have aux (n : Nat) : Nat.gcd b (2^n*t) = Nat.gcd b t := by
    induction n with
    | zero => simp
    | succ n ih =>
      rw [Nat.pow_succ', Nat.mul_assoc, Nat.gcd_mul_right_right_of_gcd_eq_one odd, ih]
  have s := Nat.gcd_sub_self_right h
  rw [hd, aux] at s
  exact s

end Decimal.RationalPaired
