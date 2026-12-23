import Std

/- Integer layout properties for the PostgreSQL binary NUMERIC adapter. -/
namespace Decimal.Postgres

-- Floor division aligns the coefficient even when its exponent is negative.
theorem weight (e groups : Int) :
    let w := e / 4 + groups - 1
    e = 4 * (w + 1 - groups) + e % 4 ∧ 0 ≤ e % 4 ∧ e % 4 ≤ 3 := by
  dsimp
  omega

-- Skipping low zero groups keeps the exponent of the retained part.
theorem stripped (e groups zeros : Int) :
    let w := e / 4 + groups - 1
    4 * (w + 1 - (groups - zeros)) = e - e % 4 + 4*zeros := by
  dsimp
  omega

-- The maximum aligned magnitude fits in twenty base-10000 groups.
theorem aligned (m padding : Nat) (hm : m ≤ 2^255) (hp : padding ≤ 3) :
    m * 10^padding < 10000^20 ∧ 10000^20 < 2^512 := by
  have h := Nat.mul_le_mul hm (Nat.pow_le_pow_right (by decide : 0 < 10) hp)
  omega

-- An additional canonical high group cannot fit even if all three
-- possible low alignment zeros are removed.
theorem too_long (m : Nat) (h : 10000^20 ≤ m) : 2^255 < m / 1000 := by omega

theorem payload (groups : Nat) (h : groups ≤ 20) :
    8 + 2 * groups ≤ 48 := by omega

end Decimal.Postgres
