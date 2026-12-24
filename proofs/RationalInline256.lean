import Std

namespace Decimal.RationalInline256

-- A low result below the first addend detects exactly one lost bit.
theorem carry (x y : Nat) (hx : x < 2^512) (hy : y < 2^512) :
    ((x+y)%2^512 < x ↔ 2^512 ≤ x+y) ∧
    (x+y)%2^512 + (if (x+y)%2^512 < x then 2^512 else 0) = x+y := by
  split <;> omega

-- If the original denominators share a factor, the accumulator fits.
-- Thus a carry never needs to participate in the second reduction.
theorem guard (a b c d g : Nat) (ha : a < 2^256) (hb : b < 2^256)
    (hc : c < 2^256) (hd : d < 2^256) (hg : 2 ≤ g) :
    a*(d/g) + c*(b/g) < 2^512 := by
  have bd (x : Nat) (hx : x < 2^256) : x/g ≤ 2^255-1 := by
    have := Nat.mul_le_mul_right (x/g) hg
    have := Nat.mul_div_le x g
    omega
  have := Nat.mul_le_mul (show a ≤ 2^256-1 by omega) (bd d hd)
  have := Nat.mul_le_mul (show c ≤ 2^256-1 by omega) (bd b hb)
  omega

theorem product (a b : Nat) (ha : a < 2^256) (hb : b < 2^256) :
    a*b < 2^512 := by
  have := Nat.mul_le_mul (show a ≤ 2^256-1 by omega) (show b ≤ 2^256-1 by omega)
  omega


-- Bounds for one multiply-subtract with incoming signed carry.
theorem difference (x y u v : Nat) (k : Int) (hx : x < 2^64) (hy : y < 2^64)
    (hu : u < 2^63) (hv : v < 2^63) (lo : -(2^63) ≤ k) (hi : k < 2^63) :
    let t := ((x*u : Nat) : Int) - ((y*v : Nat) : Int) + k;
    -(2^127) ≤ t ∧ t < 2^127 ∧ -(2^63) ≤ t/2^64 ∧ t/2^64 < 2^63 := by
  have := Nat.mul_le_mul (show x ≤ 2^64-1 by omega) (show u ≤ 2^63-1 by omega)
  have := Nat.mul_le_mul (show y ≤ 2^64-1 by omega) (show v ≤ 2^63-1 by omega)
  dsimp
  omega

-- Four carry equations telescope. The final carry vanishes for a
-- nonnegative guarded residual less than the four-word radix.
theorem limbs (x y z t a b c d i j k l : Int)
    (h₀ : x = a + 2^64*i) (h₁ : y+i = b + 2^64*j)
    (h₂ : z+j = c + 2^64*k) (h₃ : t+k = d + 2^64*l)
    (hr : 0 ≤ x + 2^64*y + 2^128*z + 2^192*t)
    (hu : x + 2^64*y + 2^128*z + 2^192*t < 2^256)
    (hl : 0 ≤ a + 2^64*b + 2^128*c + 2^192*d)
    (hh : a + 2^64*b + 2^128*c + 2^192*d < 2^256) :
    l = 0 ∧ x + 2^64*y + 2^128*z + 2^192*t = a + 2^64*b + 2^128*c + 2^192*d := by
  omega

end Decimal.RationalInline256
