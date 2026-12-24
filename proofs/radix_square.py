"""Square-specific algebra supplementing the shared interpolation checks."""
import z3 as z


def identity(name, left, right):
    # Expand as formal polynomials in unbounded integers. The checks hold
    # for either limb radix and every slice length, including a short top.
    if not z.is_true(z.simplify(z.simplify(left - right, som=True) == 0)):
        raise RuntimeError(name)
    print("PASS", name)


a, b, c, t = z.Ints("a b c t")
identity("Karatsuba square recomposition",
         (a+t*b)*(a+t*b), a*a+t*(a*a+b*b-(a-b)*(a-b))+t*t*b*b)
for point in (1, -1, 2, t):
    v = a + point*b + point*point*c
    identity(f"Toom square at {point}", v*v,
             a*a+point*(2*a*b+point*(2*a*c+b*b+point*(2*b*c+point*c*c))))
    identity(f"negative point magnitude at {point}", (-v)*(-v), v*v)
