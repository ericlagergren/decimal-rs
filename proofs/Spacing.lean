import Std

namespace Decimal.Spacing

-- Consecutive exponent bands meet at consecutive ranks. Coefficients
-- through floor(m/10) have a finer representation and are skipped.
theorem adjacent (m k : Nat) :
    let low := m/10
    let width := m-low
    (k+1)*width + (low+1) = k*width + m + 1 := by
  dsimp
  rw [Nat.add_mul, Nat.one_mul]
  omega

-- Inverting a rank above the first band by quotient and remainder
-- selects a legal coefficient and returns to the original rank.
theorem unrank (m r : Nat) (hm : 0 < m) (hr : m < r) :
    let low := m/10
    let width := m-low
    let t := r-m-1
    let c := low+1+t%width
    low < c ∧ c ≤ m ∧ (t/width+1)*width+c = r := by
  dsimp
  have h := Nat.mod_add_div (r-m-1) (m-m/10)
  have hlt := Nat.mod_lt (r-m-1) (show 0 < m-m/10 by omega)
  rw [Nat.add_mul, Nat.one_mul, Nat.mul_comm (_ / _)]
  omega

-- A band boundary is generally wider than one finer quantum.
theorem gap (m : Nat) :
    (m/10+1)*10 = m+(10-m%10) ∧ 1 ≤ 10-m%10 ∧ 10-m%10 ≤ 10 := by omega

-- Inputs have magnitude at most 2^255, with fewer than 2^63 exponents.
-- Even a distance spanning both signs fits the unsigned accumulator.
theorem capacity (m n : Nat) (hm : m ≤ 2^255) (hn : n < 2^63) :
    2 * (m + n * (m-m/10)) < 2^512 := by
  have h := Nat.mul_le_mul (Nat.le_of_lt hn) (show m-m/10 ≤ 2^255 by omega)
  omega

end Decimal.Spacing
