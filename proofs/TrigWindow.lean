import Std

namespace Decimal.TrigWindow

-- Each 19-digit chunk fits a u64. The first and last selected words
-- cover the window, with at most 18 irrelevant digits at either end.
theorem alignment (e n : Nat) (hn : 0 < n) :
    let first := e/19
    let last := (e+n+18)/19
    let tail := last*19-e-n
    first < last ∧ tail ≤ 18 ∧
    (last-first)*19 = e%19+n+tail := by
  dsimp
  omega

-- Even allowing for the alignment overhang, fixed assembly fits U1024.
-- With up to 18 extra leading digits, so does 4 * coefficient * window.
theorem capacity (w c : Nat) (hw : w < 10^228) (hc : c < 10^77) :
    10^19 < 2^64 ∧ 10^246 < 2^1024 ∧ w*c*4 < 2^1024 := by
  have h := Nat.mul_le_mul (Nat.le_of_lt hw) (Nat.le_of_lt hc)
  omega

-- One Horner step appends exactly one packed word without overflow
-- past the new decimal width.
theorem append (acc limb bound : Nat) (ha : acc < bound) (hl : limb < 10^19) :
    acc*10^19 + limb < bound*10^19 ∧
    (acc*10^19 + limb)/10^19 = acc ∧ (acc*10^19 + limb)%10^19 = limb := by
  omega

-- Exactly twelve loads at every alignment, including the trailing word.
theorem fixed_loads (e : Nat) :
    (e+210+18)/19 = e/19+12 := by omega

-- The packed table has 82810 words. The 210-digit fixed window,
-- and the higher precision retry even for 256-bit scaled operands,
-- are always inside the table at the maximum adjusted exponent.
theorem coverage (e bits places : Nat) (he : e ≤ 1572864)
    (hb : bits ≤ 256) (hp : places ≤ 260) :
    (e+210+18)/19 ≤ 82810 ∧
    (e+places+(bits+2)/3+20+18)/19 ≤ 82810 := by omega

-- W contains overlap, the requested digits and the trailing partial
-- word. Dividing by the trailing power and taking the remainder by
-- the desired scale returns exactly the requested digits.
theorem extract (leading digits trailing scale divisor : Nat)
    (hd : digits < scale) (ht : trailing < divisor) :
    ((trailing + (digits + leading * scale) * divisor) / divisor) % scale = digits := by
  rw [Nat.add_mul_div_right _ _ (show 0 < divisor by omega), Nat.div_eq_of_lt ht,
      Nat.zero_add, Nat.add_mul_mod_self_right, Nat.mod_eq_of_lt hd]

-- Discarding the reciprocal prefix changes the angle by an integer
-- number of full turns, for any integral coefficient.
theorem whole_turns (headDigits digits c scale : Nat) :
    ((digits + headDigits*scale)*c*4) % (scale*4) = (digits*c*4) % (scale*4) := by
  rw [Nat.add_mul, Nat.add_mul, show headDigits*scale*c*4 = (headDigits*c)*(scale*4) by ac_rfl,
      Nat.add_mul_mod_self_right]

-- For the BigUint retry, the missing digits contribute less than a
-- factor (4*c) to the numerator. Clearing any common denominator,
-- the strict remainder check certifies the same floor for the whole
-- interval. No assumption about the distribution of digits is needed.
theorem certify (product factor extra divisor : Nat)
    (h : product%divisor + factor < divisor) (he : extra ≤ factor) :
    (product + extra)/divisor = product/divisor := by
  have hq := Nat.mod_add_div product divisor
  rw [Nat.mul_comm divisor] at hq
  apply Nat.div_eq_of_lt_le
  · omega
  · rw [Nat.add_mul, Nat.one_mul]
    omega

end Decimal.TrigWindow
