import Std

namespace Decimal.RuntimeAlign

-- Measure both exact operands at any common finer scale. The native
-- alignment must preserve this sum for subtraction and either operand order.
theorem align (x y : Int) (gap extra : Nat) :
    (x * 10^gap + y) * 10^extra = x * 10^(gap+extra) + y * 10^extra ∧
    (y - x * 10^gap) * 10^extra = y * 10^extra - x * 10^(gap+extra) := by
  have hp : (10:Int)^(gap+extra) = 10^gap * 10^extra := by
    induction extra with
    | zero => simp
    | succ n ih => rw [← Nat.add_assoc, Int.pow_succ, ih, Int.pow_succ, Int.mul_assoc]
  simp only [hp, Int.add_mul, Int.sub_mul, Int.mul_assoc, and_self]

theorem gap (a b : Int) (ha : -2147483648 ≤ a ∧ a ≤ 2147483647)
    (hb : -2147483648 ≤ b ∧ b ≤ 2147483647) :
    0 ≤ max a b - min a b ∧ max a b - min a b ≤ 4294967295 := by omega

theorem tooWide (m k : Nat) (hm : 0 < m) (hk : 38 < k) : 2^127 < m * 10^k := by
  calc
    2^127 < 10^39 := by decide
    _ ≤ 10^k := Nat.pow_le_pow_right (by decide) hk
    _ ≤ m * 10^k := by simpa using Nat.mul_le_mul_right (10^k) hm

end Decimal.RuntimeAlign
