import Std

namespace Decimal.Polynomial

-- A pair represents a polynomial value and its first derivative at x.
-- Appending a coefficient c changes P to X*P+c. In exact arithmetic
-- it updates the derivative to P+X*P'. This models the algebra, not
-- rounding or bounded exponent behavior of the individual Rust FMAs.
def step (x : Int) (s : Int × Int) (c : Int) : Int × Int :=
  (s.1*x+c, s.2*x+s.1)

-- Discarding the derivative leaves the same value as ordinary Horner.
theorem value (x : Int) (cs : List Int) (s : Int × Int) :
    (cs.foldl (step x) s).1 = cs.foldl (fun v c => v*x+c) s.1 := by
  induction cs generalizing s with
  | nil => rfl
  | cons c cs ih => exact ih (step x s c)

-- The nonconstant path initializes both components without a zero FMA.
theorem seed (x a b : Int) :
    step x (a,0) b = (a*x+b,a) := by simp [step]

-- Characterize the derivative by the linear term at an arbitrary
-- displacement h. If the old remainder is divisible by h^2 then so
-- is the remainder after this step.
theorem linear (x h p d r c : Int) :
    (p+h*d+h*h*r)*(x+h)+c =
    (step x (p,d) c).1 + h*(step x (p,d) c).2 + h*h*(d+r*(x+h)) := by
  simp only [step, Int.add_mul, Int.mul_add, Int.mul_assoc,
      Int.mul_left_comm, Int.mul_comm, Int.add_assoc, Int.add_left_comm, Int.add_comm]

end Decimal.Polynomial
