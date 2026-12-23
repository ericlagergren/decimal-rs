import Std

namespace Decimal.Interchange256

-- Format parameters, the largest biased exponent, coefficient and payload.
theorem parameters :
    9*256/32-2 = 70 ∧ 3*2^(256/16+3) = 1572864 ∧
    (2-1572864-70 : Int) = -1572932 ∧ 1572864+1-70 = 1572795 ∧
    1572795+1572932 = 3*2^20-1 ∧ 15*256/16-10 = 230 ∧
    10^70 < 2^233 ∧ 10^69 < 2^230 := by decide

-- The canonical finite BID combination field never selects steering.
theorem bid (c q : Nat) (hc : c < 10^70) (hq : q < 3*2^20) :
    let w := q*2^233+c
    w / 2^233 = q ∧ w % 2^233 = c ∧ w < 3*2^253 := by
  dsimp
  omega

-- DPD stores the leading digit and high exponent together.
def comb (d e : Nat) := if d < 8 then e*8+d else 24+e*2+(d-8)
theorem combination (d e : Nat) (hd : d < 10) (he : e < 3) :
    let c := comb d e
    c < 30 ∧ (if c < 24 then c%8 else 8+c%2) = d ∧
    (if c < 24 then c/8 else c/2%4) = e := by
  dsimp [comb]
  split <;> split <;> omega

-- A base-1000 append followed by one long-division step recovers the group.
theorem declet (m d : Nat) (hm : m < 10^67) (hd : d < 1000) :
    (1000*m+d)/1000 = m ∧ (1000*m+d)%1000 = d ∧ 1000*m+d < 2^233 := by
  omega

-- In each step of pop, the quotient fits one limb and the scratch fits u128.
theorem limb (r w : Nat) (hr : r < 1000) (hw : w < 2^64) :
    (r*2^64+w)/1000 < 2^64 ∧ (r*2^64+w)%1000 < 1000 ∧ r*2^64+w < 2^128 := by
  omega

-- A 140-digit product shifted by up to 17 digits can exceed U512.
-- The low bin can be emitted separately without changing the integer.
theorem alignment (x s t : Nat) (h : t*s = 10^18) :
    (x/t)*10^18 + (x%t)*s = x*s := by
  rw [← h, ← Nat.mul_assoc, ← Nat.add_mul, Nat.mul_comm (x/t) t, Nat.div_add_mod x t]

set_option exponentiation.threshold 1024 in
set_option maxRecDepth 4096 in
theorem capacity :
    10^140 < 2^512 ∧ 10^157 < 2^1024 ∧
    3145797+20 ≤ 174768*18 ∧ 2*3145797+20 ≤ 349535*18 := by decide

end Decimal.Interchange256
