import Std

namespace Decimal.TrigDispatch

-- The short and wide coefficient cases of elementary::reduction_digits.
def covered (e : Int) (wide : Bool) : Prop :=
  e ≤ 33000 - (if wide then 210 else 160)

theorem dispatch (e limit : Int) (wide : Bool) (he : e ≤ limit)
    (disabled : ¬ limit + 210 > 33000) : covered e wide := by
  unfold covered
  split <;> omega

theorem fixed (scale : Int) (wide : Bool) (lower : -32768 ≤ scale) :
    covered (-scale) wide := by
  apply dispatch (-scale) 32768 wide <;> omega

theorem interchange (e limit : Int) (wide : Bool)
    (format : limit = 96 ∨ limit = 384 ∨ limit = 1536 ∨ limit = 6144)
    (he : e ≤ limit) : covered e wide := by
  apply dispatch e limit wide he
  omega

-- At the maximum decimal256 quantum exponent both lengths exceed the prefix.
theorem wide_needs_extension (wide : Bool) : ¬ covered (1572864 - 69) wide := by
  unfold covered
  split <;> omega

end Decimal.TrigDispatch
