import Std

/-! Integer identities for the exact single-word cofactor stream.
The inverse is represented by any integer in its residue class. -/
namespace RationalCofactor

theorem lift (d v : Int) :
    1 - d * (v * (2 - d * v)) = (1 - d * v) * (1 - d * v) := by
  rw [← Int.mul_assoc d v, Int.sub_mul, Int.one_mul, Int.mul_sub, Int.mul_sub, Int.mul_one]
  omega

theorem doublePrecision (d v e m : Int) (h : 1 - d * v = m * e) :
    1 - d * (v * (2 - d * v)) = (m * m) * (e * e) := by
  rw [lift, h]
  ac_rfl

theorem lowDigit (d v x c t : Int) (h : d * v = 1 + 2^64 * t) :
    (d * ((x - c) * v) + c) % 2^64 = x % 2^64 := by
  rw [Int.mul_left_comm, h, Int.mul_add, Int.mul_one, Int.mul_left_comm (x - c) (2^64)]
  generalize (x - c) * t = k
  omega

theorem join (x q d c k n rest : Nat) (low : d*q+c=x+2^64*k)
    (high : d*rest+k=n) : d*(q+2^64*rest)+c = x+2^64*n := by
  rw [Nat.mul_add, Nat.mul_left_comm d (2^64), ← high, Nat.mul_add]
  omega

theorem bound (d q c : Nat) (hd : d < 2^64) (hq : q < 2^64) (hc : c < d) :
    q*d+c < 2^128 ∧ (q*d+c)/2^64 < d := by
  have h := Nat.mul_le_mul_right d (show q+1 ≤ 2^64 by omega)
  rw [Nat.add_mul, Nat.one_mul] at h
  omega

end RationalCofactor
