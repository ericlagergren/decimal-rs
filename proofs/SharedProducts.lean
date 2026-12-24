import Std

namespace Decimal.SharedProducts

-- The odd split writes 2h low and 2(n-h) high output words.
-- After allocating the differences and the middle product, the child
-- still has its 6h-word induction hypothesis.
theorem karatsuba (n h : Nat) (width : 32 ≤ n)
    (half : h = (n+1)/2) :
    n-h ≤ h ∧ h < n ∧ 2*h+2*(n-h) = 2*n ∧
    2*(2*h+1)+6*h ≤ 6*n ∧ h+(2*h+1) ≤ 2*n := by
  omega

-- All three evaluation products and two operands remain live.
-- Even a child requiring the full transform bound fits in the tail.
theorem toom (n h e : Nat) (width : 32 ≤ n)
    (third : h = (n+2)/3) (eval : e = h+1) :
    2*h < n ∧ n-2*h ≤ h ∧ e < n ∧ 3*(2*e)+2*e = 8*e ∧
    8*e+8*e ≤ 8*n ∧ 8*e+16*e ≤ 16*n ∧ 2*h+2*e ≤ 2*n := by
  omega

-- Signed F(-1) is combined before the exact halves. Recover all
-- three interior coefficients using only linear integer identities.
theorem interpolate (c0 c1 c2 c3 c4 p m t : Int)
    (one : p = c0+c1+c2+c3+c4)
    (minus : m = c0-c1+c2-c3+c4)
    (two : t = c0+2*c1+4*c2+8*c3+16*c4) :
    let even := (p+m)/2
    let odd := p-even
    let mid := even-c0-c4
    let triple := (t-c0-16*c4)/2-2*mid-odd
    (p+m)%2 = 0 ∧ (t-c0-16*c4)%2 = 0 ∧ triple%3 = 0 ∧
    mid = c2 ∧ triple/3 = c3 ∧ odd-triple/3 = c1 := by
  dsimp
  omega

end Decimal.SharedProducts
