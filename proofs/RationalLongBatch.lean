import Std

namespace Decimal.RationalLongBatch

-- Both a complete quotient and the last partial quotient are row
-- operations. The common divisors survive even when the prefixes
-- and the complete operands have different Euclidean quotients.
theorem step (x y q : Int) (k : Int) :
    (k ∣ x ∧ k ∣ y) ↔ (k ∣ y ∧ k ∣ x - q*y) := by
  have mul (h : k ∣ y) : k ∣ q*y := by
    obtain ⟨z, hz⟩ := h
    exact ⟨q*z, by rw [hz, ← Int.mul_assoc, Int.mul_comm q k, Int.mul_assoc]⟩
  constructor
  · exact fun ⟨a,b⟩ => ⟨b, Int.dvd_sub a (mul b)⟩
  · intro ⟨a,b⟩
    have := Int.dvd_add b (mul a)
    rw [Int.sub_add_cancel] at this
    exact ⟨this,a⟩

theorem quotient (u v : Nat) (hu : u < 2^128) (hv : 2^64 ≤ v) :
    u/v < 2^64 := by
  apply (Nat.div_lt_iff_lt_mul (by omega : 0 < v)).mpr
  have := Nat.mul_le_mul_left (2^64) hv
  omega

theorem trial (p q c : Nat) (hp : p < 2^63) (hq : q < 2^64) (hc : c < 2^63) :
    p+q*c < 2^127 := by
  have := Nat.mul_le_mul (show q ≤ 2^64-1 by omega) (show c ≤ 2^63-1 by omega)
  omega

theorem partialStep (q v r : Nat) (hq : 1 < q) (hv : 2^64 ≤ v) (hr : r < 2^63) :
    (q-1)*v + (r+v) = q*v+r ∧ 2^63 ≤ r+v ∧ r+v < q*v+r := by
  have := Nat.mul_le_mul_right v (show 2 ≤ q by omega)
  rw [Nat.sub_mul, Nat.one_mul]
  omega

-- With opposite signs the negative suffix is the only possible
-- downward error. This covers either row by permuting its arguments.
theorem suffix (r a b x y scale : Nat) (guard : 2^63 ≤ r)
    (neg : b < 2^63) (hy : y < scale) : b*y < r*scale + a*x := by
  have := Nat.mul_lt_mul_of_lt_of_lt (show b < r by omega) hy
  omega

end Decimal.RationalLongBatch
