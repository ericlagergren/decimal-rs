import Std

namespace Decimal.RationalCarry

-- Baseline ADC and SBB produce a word and one flag. In subtraction
-- the signed high digit is the negative of the borrow flag.
theorem adc (a b c : Nat) (ha : a < 2^64) (hb : b < 2^64) (hc : c ≤ 1) :
    (a+b+c)/2^64 ≤ 1 ∧
    (a+b+c)%2^64 + 2^64*((a+b+c)/2^64) = a+b+c := by omega

theorem sbb (a b c : Int) (ha : 0 ≤ a ∧ a < 2^64) (hb : 0 ≤ b ∧ b < 2^64)
    (hc : 0 ≤ c ∧ c ≤ 1) :
    let flag : Int := if a < b+c then 1 else 0
    (a-b-c)%2^64 - 2^64*flag = a-b-c := by
  dsimp
  split <;> omega

-- The same invariant propagates the carry or borrow when appending
-- one more word. For subtraction take b and c with negative signs.
theorem chain (a b c out next u v : Int) (h : out+2^64*next = a+b+c) :
    out+2^64*(u+v+next) = (a+2^64*u)+(b+2^64*v)+c := by omega

end Decimal.RationalCarry
