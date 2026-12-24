import Std

namespace Decimal.ScanGroups

-- Folding eight validated bytes in one word has exactly the scalar
-- effect. Leading zeros are significant here only after scanning starts.
def next (n d : Nat) : Nat := n*10+d

theorem group (w a b c d e f g h : Nat) :
    next (next (next (next (next (next (next (next w a) b) c) d) e) f) g) h =
    w*100000000 + (a*10000000+b*1000000+c*100000+d*10000+
                   e*1000+f*100+g*10+h) := by
  unfold next
  omega

theorem room (w v len kept : Nat) (hw : w < 10^len)
    (hv : v < 100000000) (hl : len ≤ 11) (hk : kept ≤ 70) :
    w*100000000+v < 2^64 ∧ len+8 ≤ 19 ∧ kept+8 ≤ 78 := by
  have upper := Nat.pow_le_pow_right (by decide : 0 < 10) hl
  omega

-- Dropped digits contribute one each to the exponent before the point
-- and cancel the point adjustment afterwards.
theorem scale (e : Int) (point : Bool) :
    e - 8*(if point then 1 else 0) + 8 =
    e + (if point then 0 else 8) := by cases point <;> simp <;> omega

theorem sticky (a b c d e f g h : Nat) :
    a*10000000+b*1000000+c*100000+d*10000+e*1000+f*100+g*10+h = 0 ↔
    a = 0 ∧ b = 0 ∧ c = 0 ∧ d = 0 ∧ e = 0 ∧ f = 0 ∧ g = 0 ∧ h = 0 := by
  omega

end Decimal.ScanGroups
