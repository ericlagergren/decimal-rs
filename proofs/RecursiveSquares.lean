import Std

namespace Decimal.RecursiveSquares

-- The difference occupies the beginning of mid and can be discarded
-- before reconstruction. Its square needs exactly 2h output words.
theorem kar (n h : Nat) (width : 32 ≤ n) (half : h = (n+1)/2) :
    n-h ≤ h ∧ h < n ∧ 2*h ≤ 2*h+1 ∧
    2*(2*h+1)+6*h ≤ 6*n ∧ h+(2*h+1) ≤ 2*n := by
  omega

-- Three 2e products and one e-word point. Even if a recursive child
-- needs the full transform bound, 7n words suffice at these widths.
theorem toom (n h e : Nat) (width : 64 ≤ n)
    (third : h = (n+2)/3) (eval : e = h+1) :
    2*h < n ∧ n-2*h ≤ h ∧ e < n ∧ 3*(2*e)+e = 7*e ∧
    7*e+12*e ≤ 7*n ∧ 2*h+2*e ≤ 2*n := by
  omega

-- The BigUint adapter reserves one input, one output and the square
-- scratch. The production guard keeps the word count in usize on i686.
theorem binary (n t : Nat) (limit : n ≤ 67108864) (width : t ≤ 4*n) :
    n+2*n+4*n+2*t = 7*n+2*t ∧ 7*n+2*t < 4294967296 := by
  omega

end Decimal.RecursiveSquares
