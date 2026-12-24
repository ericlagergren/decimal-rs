import Std

/- Integer model after selecting common powers of ten on each axis.
   The existing means proof covers quotient digits with an unseen tail. -/
namespace Decimal.Moments

def centered (n sx sy dot : Int) := n * dot - sx * sy

-- Translate both axes before taking products. This is the same numerator
-- even if the first observation is extremely far from zero.
theorem translation (n sx sy dot a b : Int) :
    centered n (sx - n*a) (sy - n*b) (dot - a*sy - b*sx + n*a*b) =
    centered n sx sy dot := by
  simp only [centered, Int.mul_sub, Int.sub_mul, Int.mul_add,
    Int.mul_assoc, Int.mul_comm, Int.mul_left_comm]
  omega

-- Dot products and both sums distribute over digit blocks.
theorem split (n x y u v d e : Int) :
    centered n (x+u) (y+v) (d+e) =
    n*d + n*e - x*y - x*v - u*y - u*v := by
  simp only [centered, Int.mul_add, Int.add_mul]
  omega

-- Dividing by n and then by the population/sample divisor yields
-- the same integer quotient as dividing by their full product.
theorem quotient (x n d : Nat) : (x/n)/d = x/(n*d) := Nat.div_div_eq_div_mul x n d

-- A tail from either division precludes exactness.
theorem residual (x n d : Nat) (hn : 0 < n) :
    x % (n*d) = 0 ↔ x % n = 0 ∧ (x/n) % d = 0 := by
  rw [← Nat.dvd_iff_mod_eq_zero, ← Nat.dvd_iff_mod_eq_zero, ← Nat.dvd_iff_mod_eq_zero]
  constructor
  · rintro ⟨k, rfl⟩
    rw [Nat.mul_assoc, Nat.mul_div_cancel_left _ hn]
    exact ⟨⟨d*k, rfl⟩, ⟨k, rfl⟩⟩
  · rintro ⟨h, k, hk⟩
    exact ⟨k, by rw [Nat.mul_assoc, ← hk, Nat.mul_div_cancel' h]⟩

-- Limits for raw inputs, products and the diagonal of the convolution.
theorem capacity :
    (2^64-1) * (10^18-1) < (2^127 : Nat) ∧
    (2^127 : Nat) * 2^127 < 2^256 ∧
    5*(2^29+1)*10^18 < (2^127 : Nat) ∧
    (2^64-1 : Nat)^2 < 2^128 := by decide +kernel

end Decimal.Moments

namespace Decimal.Moments

-- A single u64 division loses at most two leading base-10^18 words.
-- With two divisions, at least ten words remain for the existing norm root.
theorem retained (n d : Nat) (hn : n < 2^64) (hd : d < 2^64) :
    n < (10^18)^2 ∧ d < (10^18)^2 ∧
    10^(18*9) * (n*d) ≤ 10^(18*13) := by
  have h := Nat.mul_le_mul (Nat.le_of_lt hn) (Nat.le_of_lt hd)
  omega

-- Dividing before the integer square root preserves the adjacent-square
-- inequalities and exactness if the division remainder is retained.
theorem root_ratio (a d q : Nat) (hd : 0 < d)
    (lo : q*q ≤ a/d) (hi : a/d < (q+1)*(q+1)) :
    q*q*d ≤ a ∧ a < (q+1)*(q+1)*d ∧
    (a = q*q*d ↔ a/d = q*q ∧ a%d = 0) := by
  refine ⟨(Nat.le_div_iff_mul_le hd).mp lo, (Nat.div_lt_iff_lt_mul hd).mp hi, ?_⟩
  constructor
  · intro h
    rw [h, Nat.mul_div_cancel _ hd, Nat.mul_mod_left]
    exact ⟨rfl, rfl⟩
  · rintro ⟨h, hz⟩
    have eq := Nat.div_add_mod a d
    rw [h, hz, Nat.add_zero, Nat.mul_comm] at eq
    exact eq.symm

end Decimal.Moments

namespace Decimal.Moments

-- Each column denotes its signed integer at a common decimal scale.
structure Totals where
  n : Nat
  sx : Int
  sy : Int
  dot : Int

def merge (a b : Totals) : Totals :=
  ⟨a.n + b.n, a.sx + b.sx, a.sy + b.sy, a.dot + b.dot⟩

def totals : List (Int × Int) → Totals
  | [] => ⟨0,0,0,0⟩
  | (x,y) :: rows => merge ⟨1,x,y,x*y⟩ (totals rows)

theorem commutative (a b : Totals) : merge a b = merge b a := by
  simp [merge, Nat.add_comm, Int.add_comm]

theorem associative (a b c : Totals) :
    merge (merge a b) c = merge a (merge b c) := by
  simp [merge, Nat.add_assoc, Int.add_assoc]

-- In particular, centering can be deferred until after the last merge.
theorem partition (xs ys : List (Int × Int)) :
    totals (xs ++ ys) = merge (totals xs) (totals ys) := by
  induction xs with
  | nil => simp [totals, merge]
  | cons xy xs ih =>
    cases xy
    simp only [List.cons_append, totals, ih, associative]

-- The count check suffices to protect each signed radix slot. Opposite
-- signs and slots missing from either side obey the same bound.
theorem slot (a b n m : Int) (count : n + m < 2^64)
    (ax : -(10^18-1)*n ≤ a ∧ a ≤ (10^18-1)*n)
    (bx : -(10^18-1)*m ≤ b ∧ b ≤ (10^18-1)*m) :
    (-(10^18-1)*(n+m) ≤ a+b ∧ a+b ≤ (10^18-1)*(n+m)) ∧
    -(2^124) < a+b ∧ a+b < 2^124 := by omega

-- The largest pair of bounded magnitudes, including signed minima,
-- still fits ten radix digits after exponent alignment.
theorem rowCapacity : (2^255 : Nat)^2 * 10^17 < (10^18)^10 := by decide +kernel

end Decimal.Moments
