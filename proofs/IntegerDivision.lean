import Std

namespace Decimal.IntegerDivision

-- Given the Euclidean invariant before processing a quotient bit, either
-- subtract the shifted divisor or keep the current remainder.
theorem step (n q d r : Nat) (h : n = q*d + r) (hr : r < 2*d) :
    let bit := if d ≤ r then 1 else 0
    let rem := if d ≤ r then r-d else r
    n = (q+bit)*d + rem ∧ rem < d := by
  dsimp
  split <;> simp [Nat.add_mul] <;> omega

-- Keep the residue modulo 2d when the whole quotient is too large.
theorem parity (q r d : Nat) (hr : r < d) :
    (q*d+r) % (2*d) = (q%2)*d+r := by
  have h := Nat.mod_add_div q 2
  have bound : (q%2)*d+r < 2*d := by
    have h2 := Nat.mod_lt q (show 0<2 by decide)
    have le := Nat.mul_le_mul_right d (show q%2 ≤ 1 by omega)
    omega
  calc
    (q*d+r) % (2*d) = ((q%2)*d+r+(2*d)*(q/2)) % (2*d) := by
      have eq := congrArg (fun v => v*d) h
      dsimp at eq
      rw [Nat.add_mul, Nat.mul_right_comm 2] at eq
      rw [← eq, Nat.add_right_comm]
    _ = (q%2)*d+r := by rw [Nat.add_mul_mod_self_left, Nat.mod_eq_of_lt bound]

-- Moving to the adjacent quotient reverses the residual's sign.
theorem adjust (q r d : Int) (hr : 0 < r) (hd : r < d) :
    q*d+r = (q+1)*d-(d-r) ∧ 0 < d-r ∧ d-r < d := by
  rw [Int.add_mul, Int.one_mul]
  omega

-- Both operands of every modular product fit in four limbs.
theorem capacity : 10^77 < 2^256 ∧ 10^154 < 2^512 ∧
    2 * 2^255 = 2^256 := by decide +kernel

end Decimal.IntegerDivision
