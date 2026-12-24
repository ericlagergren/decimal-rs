import Std

namespace Decimal.RationalLehmer

-- A coefficient times a discarded suffix has the following lower bound.
theorem suffix (u a s : Int) (ha : 0 ≤ a) (hs : a ≤ s) :
    - (u.natAbs : Int) * s ≤ u * a := by
  have h : - (u.natAbs : Int) ≤ u := by omega
  exact Int.le_trans (Int.mul_le_mul_of_nonpos_left (by omega) hs)
    (Int.mul_le_mul_of_nonneg_right h ha)

-- Any accepted row acts nonnegatively on the full operands, regardless
-- of the discarded suffixes. The proof allows equality at the guard.
theorem guard (x y a b s u v : Int) (ha : 0 ≤ a) (hb : 0 ≤ b)
    (la : a ≤ s) (lb : b ≤ s)
    (ok : (u.natAbs : Int) + v.natAbs ≤ u*x + v*y) :
    0 ≤ u*(x*s+a) + v*(y*s+b) := by
  have h := Int.mul_le_mul_of_nonneg_right ok (show 0 ≤ s by omega)
  rw [Int.add_mul, Int.add_mul] at h
  have hu := suffix u a s ha la
  have hv := suffix v b s hb lb
  rw [Int.neg_mul] at hu hv
  rw [Int.mul_add, Int.mul_add, ← Int.mul_assoc, ← Int.mul_assoc]
  omega

-- A predicted step is an exact elementary row operation.
theorem row (u v w z q a b : Int) :
    (u-q*w)*a + (v-q*z)*b = (u*a + v*b) - q*(w*a + z*b) := by
  rw [Int.sub_mul, Int.sub_mul, Int.mul_add, Int.mul_assoc, Int.mul_assoc]
  omega

-- Even if the predicted quotient differs from floor(a/b), every accepted
-- step preserves the gcd and strictly decreases the sum.
theorem step (a b r q : Nat) (hb : 0 < b) (hq : 0 < q) (h : a = r + q*b) :
    Nat.gcd b r = Nat.gcd a b ∧ b+r < a+b := by
  have := Nat.mul_pos hq hb
  exact ⟨by rw [h, Nat.gcd_add_mul_right_left, Nat.gcd_comm], by omega⟩

-- Splitting a signed accumulator into a low word and an arithmetic carry.
theorem limb (t : Int) :
    t % 2^64 + 2^64 * (t / 2^64) = t := by omega

end Decimal.RationalLehmer
