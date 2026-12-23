import Std
namespace Decimal.Quadrature

-- For the cubic a + bt + ct² + dt³ over t in [0,2], multiply
-- Simpson's formula and the analytic integral by three.
theorem cubic (a b c d : Int) :
    a + 4*(a+b+c+d) + (a+2*b+4*c+8*d) = 6*a+6*b+8*c+12*d := by omega

-- The linear trapezoid rule over [0,1], scaled by two.
theorem linear (a b : Int) : a + (a+b) = 2*a+b := by omega

-- Combining adjacent panels assigns weight two at shared endpoints.
theorem panels (a b c d e : Int) :
    (a+4*b+c)+(c+4*d+e) = a+4*b+2*c+4*d+e := by omega

-- Repeating each sample up to four times still leaves room for carry.
theorem capacity : 4*2^64*(10^18+1) < 2^127 := by decide +kernel
end Decimal.Quadrature
