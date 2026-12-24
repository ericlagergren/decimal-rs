import Std

namespace Decimal.Gcd

-- Replace the larger operand by the difference.
theorem difference (a b : Nat) (h : b ≤ a) : Nat.gcd (a-b) b = Nat.gcd a b :=
  Nat.gcd_sub_self_left h

-- An odd operand shares no factor of two, so any may be shifted out.
theorem shift (k a b : Nat) (h : b % 2 = 1) :
    Nat.gcd (2^k*a) b = Nat.gcd a b := by
  induction k with
  | zero => rw [Nat.pow_zero, Nat.one_mul]
  | succ k ih =>
    rw [Nat.pow_succ, Nat.mul_comm (2^k), Nat.mul_assoc,
      Nat.gcd_mul_right_left_of_gcd_eq_one (by rw [Nat.gcd_rec, h, Nat.gcd_one_left]), ih]

-- Both operands start as odd numbers shifted by i and j.
theorem twos (i j a b : Nat) (ha : a % 2 = 1) (hb : b % 2 = 1) :
    Nat.gcd (2^i*a) (2^j*b) = Nat.gcd a b * 2^(min i j) := by
  rcases Nat.le_total i j with h | h
  · rw [Nat.min_eq_left h, ← Nat.sub_add_cancel h, Nat.pow_add,
      Nat.mul_comm (2^(j-i)), Nat.mul_assoc, Nat.gcd_mul_left,
      Nat.gcd_comm, shift _ _ _ ha, Nat.gcd_comm, Nat.mul_comm]
  · rw [Nat.min_eq_right h, ← Nat.sub_add_cancel h, Nat.pow_add,
      Nat.mul_comm (2^(i-j)), Nat.mul_assoc, Nat.gcd_mul_left,
      shift _ _ _ hb, Nat.mul_comm]

-- After a borrow the wrapped difference is a+m-b. Adding it to b selects
-- the smaller operand, and its complement plus one is the magnitude.
theorem borrow (m a b : Nat) (ha : a < m) (hb : b < m) (h : a < b) :
    (b + (a+m-b)) % m = a ∧ m - (a+m-b) = b-a := by
  constructor
  · rw [show b+(a+m-b) = a+m by omega, Nat.add_mod_right, Nat.mod_eq_of_lt ha]
  · omega

-- The difference of odd operands is even, so the sum of the operands
-- decreases and the loop ends.
theorem progress (a b k d : Nat) (ha : a % 2 = 1) (hb : b % 2 = 1)
    (h : b < a) (e : a-b = 2^k*d) (hd : d % 2 = 1) :
    2*d ≤ a-b ∧ d+b < a+b := by
  have hk : k ≠ 0 := by
    intro z
    subst z
    omega
  obtain ⟨n, rfl⟩ := Nat.exists_eq_succ_of_ne_zero hk
  have p : 0 < 2^n := Nat.two_pow_pos n
  have q : 1*d ≤ 2^n*d := Nat.mul_le_mul_right d p
  rw [Nat.pow_succ, Nat.mul_comm (2^n), Nat.mul_assoc] at e
  omega

-- The remainder that brings a two-word operand below a one-word operand.
theorem remainder (a b : Nat) : Nat.gcd (a%b) b = Nat.gcd a b := by
  rw [← Nat.gcd_rec, Nat.gcd_comm]

end Decimal.Gcd
