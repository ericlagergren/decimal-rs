import Std

namespace Decimal.RationalRowCarries

-- The low and high lists keep the same radix weights as the inputs.
def value : List Nat → Nat
  | [] => 0
  | a :: t => a + 2^64 * value t

theorem twoPass (xs : List Nat) (y : Nat) :
    value xs * y = value (xs.map fun x => (x*y)%2^64) +
      2^64 * value (xs.map fun x => (x*y)/2^64) := by
  induction xs with
  | nil => simp [value]
  | cons x xs ih =>
    simp only [value, List.map_cons]
    rw [Nat.add_mul, Nat.mul_assoc, ih, Nat.mul_add, Nat.mul_add]
    omega

-- P = 2^(64 * number of active words). The accumulator initially
-- fits in those words. A single empty top word suffices for both passes.
theorem noLostCarry (P x y acc : Nat)
    (hx : x < P) (hy : y < 2^64) (ha : acc < P) :
    acc + x*y < P*2^64 := by
  have := Nat.mul_le_mul (Nat.le_of_lt hx) (show y ≤ 2^64-1 by omega)
  rw [Nat.mul_sub, Nat.mul_one] at this
  omega

theorem adc (a b c : Nat) (ha : a < 2^64) (hb : b < 2^64) (hc : c ≤ 1) :
    let t := a + b
    let v := t%2^64 + c
    let k := if t ≥ 2^64 ∨ v ≥ 2^64 then 1 else 0
    v%2^64 + 2^64*k = a+b+c := by
  dsimp
  split <;> omega

-- The incoming carry is the inverse of a borrow. The outgoing
-- carry has the same convention, including the equality boundary.
theorem complement (a b borrow : Nat)
    (ha : a < 2^64) (hb : b < 2^64) (hc : borrow ≤ 1) :
    let t := a + (2^64-1-b) + (1-borrow)
    (t ≥ 2^64 ↔ a ≥ b+borrow) ∧
      t%2^64 = (a+2^64-b-borrow)%2^64 := by
  dsimp
  omega

end Decimal.RationalRowCarries
