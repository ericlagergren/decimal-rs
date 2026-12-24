import Std
namespace Decimal.RationalBackend

-- Repacking a base-2^64 digit as low and high 32-bit digits preserves
-- the represented value, including zero words inside the magnitude.
theorem pack (x rest : Nat) :
    x + 2^64 * rest = x % 2^32 + 2^32 * (x / 2^32 + 2^32 * rest) := by omega

theorem high (x : Nat) (h : x < 2^64) : x / 2^32 < 2^32 := by omega

end Decimal.RationalBackend
