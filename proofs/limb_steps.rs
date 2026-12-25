//! Proofs for the carry loops and single long division steps on limbs.
//! The quotient estimates follow Möller and Granlund, Improved division by
//! invariant integers.
use vstd::{
    arithmetic::div_mod::{lemma_fundamental_div_mod, lemma_fundamental_div_mod_converse},
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecBitAnd, SpecBitOr, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecNeg,
        SpecOrd, SpecShl, SpecShr, SpecSub, int, verus,
    },
};

verus! {
// The standard library has no specification for these. Their documentation
// states the wrapped result and whether it wrapped.
pub assume_specification [u64::overflowing_add] (x: u64, y: u64) -> (z: (u64, bool))
    ensures x+y == z.0+bit(z.1)*18446744073709551616;
pub assume_specification [u64::overflowing_sub] (x: u64, y: u64) -> (z: (u64, bool))
    ensures x-y == z.0-bit(z.1)*18446744073709551616;
pub assume_specification [u128::overflowing_add] (x: u128, y: u128) -> (z: (u128, bool))
    ensures x+y == z.0+bit(z.1)*340282366920938463463374607431768211456;
pub assume_specification [u128::overflowing_sub] (x: u128, y: u128) -> (z: (u128, bool))
    ensures x-y == z.0-bit(z.1)*340282366920938463463374607431768211456;

pub open spec fn bit(x: bool) -> int { if x { 1 } else { 0 } }
pub open spec fn weight(n: int) -> int decreases n { if n <= 0 { 1 } else { weight(n-1)*base() } }
/// The low n limbs, least significant first.
pub open spec fn value<const N: usize>(a: [u64; N], n: int) -> int decreases n {
    if n <= 0 { 0 } else { value(a,n-1)+a[n-1]*weight(n-1) }
}
/// The low n limbs of a with one more limb below them.
pub open spec fn brought<const N: usize>(a: [u64; N], next: u64, n: int) -> int {
    if n <= 0 { 0 } else { value(a,n-1)*base()+next }
}

pub proof fn frame<const N: usize>(a: [u64; N], c: [u64; N], n: int)
    requires n <= N, forall|i: int| 0 <= i < n ==> a[i] == c[i],
    ensures value(a,n) == value(c,n),
    decreases n,
{ if n > 0 { frame(a,c,n-1); } }

pub proof fn bounded<const N: usize>(a: [u64; N], n: int)
    requires 0 <= n <= N,
    ensures 0 <= value(a,n) < weight(n), weight(n) >= 1,
    decreases n,
{
    if n > 0 {
        bounded(a,n-1);
        let (w,x,y) = (weight(n-1),a[n-1] as int,value(a,n-1));
        assert(0 <= y+x*w < w*base()) by(nonlinear_arith) requires 0 <= y < w, 0 <= x <= base()-1;
        assert(w*base() >= 1) by(nonlinear_arith) requires w >= 1, base() >= 1;
    }
}

pub proof fn zeros<const N: usize>(a: [u64; N], n: int, m: int)
    requires 0 <= n <= m <= N, forall|i: int| n <= i < m ==> a[i] == 0,
    ensures value(a,m) == value(a,n),
    decreases m-n,
{ if m > n { zeros(a,n,m-1); } }

pub proof fn bring<const N: usize>(a: [u64; N], next: u64, i: int)
    requires 0 <= i <= N,
    ensures brought(a,next,i+1) == brought(a,next,i)+(if i == 0 { next } else { a[i-1] })*weight(i),
{
    if i > 0 {
        let (y,x,w) = (value(a,i-1),a[i-1] as int,weight(i-1));
        assert((y+x*w)*base()+next == y*base()+next+x*(w*base())) by(nonlinear_arith);
    }
}

// One column of a sum, difference or product with a limb.
pub proof fn column(p: int, w: int, x: int, z: int, c: int, d: int)
    requires x+c == z+d*base(),
    ensures p+x*w+c*w == p+z*w+d*(w*base()),
{
    assert(x*w+c*w == z*w+d*(w*base())) by(nonlinear_arith) requires x+c == z+d*base();
}

pub proof fn halves(t: u128)
    ensures (t >> 64) as u64 == t as int/base(), (t >> 64) == t as int/base(), t as u64 == t as int%base(),
{
    assert((t >> 64) as u64 == t/18446744073709551616 && t >> 64 == t/18446744073709551616
        && t as u64 == t%18446744073709551616) by(bit_vector);
}

pub proof fn join(h: u64, l: u64)
    ensures ((h as u128) << 64 | l as u128) == h*base()+l,
{
    assert(((h as u128) << 64 | l as u128) == (h as u128)*18446744073709551616+l as u128) by(bit_vector);
}

pub proof fn mask(x: u64, m: u64)
    ensures m == 0 ==> x & m == 0 && m & x == 0,
        m == 18446744073709551615 ==> x & m == x && m & x == x,
{
    assert(m == 0 ==> x & m == 0 && m & x == 0) by(bit_vector);
    assert(m == 18446744073709551615 ==> x & m == x && m & x == x) by(bit_vector);
}

pub proof fn product(x: int, y: int, m: int)
    requires 0 <= x < m, 0 <= y < m,
    ensures 0 <= x*y <= (m-1)*(m-1), (m-1)*(m-1) == m*m-2*m+1,
{
    assert(0 <= x*y <= (m-1)*(m-1)) by(nonlinear_arith) requires 0 <= x <= m-1, 0 <= y <= m-1;
    assert((m-1)*(m-1) == m*m-2*m+1) by(nonlinear_arith);
}

// Equal modulo m and close enough to differ by at most one m.
pub proof fn wrapped(r: int, x: int, j: int, m: int)
    requires x == r+j*m, -m < r < m, 0 <= x < m,
    ensures x == if r < 0 { r+m } else { r },
{
    assert(j == if r < 0 { 1int } else { 0int }) by(nonlinear_arith) requires x == r+j*m, -m < r < m, 0 <= x < m;
}

pub open spec fn base() -> int { 18446744073709551616int }
/// v + base is the floor of (m - 1) / d.
pub open spec fn inverts(d:int, v:int, m:int) -> bool { (v+base())*d < m <= (v+base()+1)*d }

proof fn word_identity(b:int,u:int,low:int,d:int,w:int,q:int,t:int)
    requires w*u+low == q*b+t,
    ensures b*(u*b+low-(q+1)*d) == u*(b*b-w*d)+low*(b-d)+t*d-b*d,
{
    assert(b*(u*b+low-(q+1)*d) == b*(u*b+low)-(q*b+b)*d) by(nonlinear_arith);
    assert((q*b+b)*d == (w*u+low-t+b)*d);
    assert(b*(u*b+low) == u*(b*b)+low*b) by(nonlinear_arith);
    assert((w*u+low-t+b)*d == u*(w*d)+low*d-t*d+b*d) by(nonlinear_arith);
    assert(u*(b*b-w*d) == u*(b*b)-u*(w*d)) by(nonlinear_arith);
    assert(low*(b-d) == low*b-low*d) by(nonlinear_arith);
}

proof fn pair_identity(b:int,h:int,l:int,low:int,d:int,w:int,q:int,t:int)
    requires w*h+l == q*b+t,
    ensures b*((h*b+l)*b+low-(q+1)*d) == h*(b*b*b-w*d)+l*(b*b-d)+low*b+t*d-b*d,
{
    assert(b*((h*b+l)*b+low-(q+1)*d) == b*((h*b+l)*b+low)-(q*b+b)*d) by(nonlinear_arith);
    assert((q*b+b)*d == (w*h+l-t+b)*d);
    assert(b*((h*b+l)*b+low) == h*(b*b*b)+l*(b*b)+low*b) by(nonlinear_arith);
    assert((w*h+l-t+b)*d == h*(w*d)+l*d-t*d+b*d) by(nonlinear_arith);
    assert(h*(b*b*b-w*d) == h*(b*b*b)-h*(w*d)) by(nonlinear_arith);
    assert(l*(b*b-d) == l*(b*b)-l*d) by(nonlinear_arith);
}

// k is what the inverse leaves of m.
pub proof fn estimate_word(u:int, low:int, d:int, v:int, q:int, t:int)
    requires base() <= 2*d, d < base(), 0 <= u < d, 0 <= low < base(), 0 <= v < base(),
        inverts(d,v,base()*base()), (v+base())*u+low == q*base()+t, 0 <= t < base(),
    ensures ({ let r = u*base()+low-(q+1)*d;
        -d <= r && t-base() < r && (r < base()-d || r < t) && 0 <= q < base() }),
{
    let b = base();
    let k = b*b-(v+b)*d;
    let r = u*b+low-(q+1)*d;
    assert(1 <= k <= d) by(nonlinear_arith) requires (v+b)*d < b*b <= (v+b+1)*d, k == b*b-(v+b)*d;
    word_identity(b,u,low,d,v+b,q,t);
    assert(0 <= u*k <= (d-1)*d) by(nonlinear_arith) requires 0 <= u <= d-1, 1 <= k <= d;
    assert(0 <= low*(b-d) <= (b-1)*(b-d)) by(nonlinear_arith) requires 0 <= low <= b-1, d < b;
    assert(0 <= t*d) by(nonlinear_arith) requires 0 <= t, 0 < d;
    assert(-d <= r) by(nonlinear_arith) requires b*r >= -b*d, b > 0;
    assert(t-b < r) by(nonlinear_arith)
        requires b*r >= t*d-b*d, 0 <= t < b, 0 < d < b, b > 0;
    if r >= b-d && r >= t {
        assert(false) by(nonlinear_arith) requires r >= b-d, r >= t, 0 < d < b,
            b*r <= (d-1)*d+(b-1)*(b-d)+t*d-b*d;
    }
    assert(0 <= q) by(nonlinear_arith) requires (v+b)*u+low == q*b+t, t < b, 0 <= u, 0 <= low, 0 <= v, b > 0;
    assert(q < b) by(nonlinear_arith) requires (v+b)*d < b*b, (v+b)*u+low == q*b+t, 0 <= t, u <= d-1, 0 <= v, low < b, b > 0;
}

pub proof fn estimate_pair(h:int, l:int, low:int, d1:int, d0:int, v:int, q:int, t:int)
    requires base() <= 2*d1, 0 <= d1 < base(), 0 <= d0 < base(), 0 <= h, 0 <= l < base(),
        h*base()+l < d1*base()+d0, 0 <= low < base(), 0 <= v < base(),
        inverts(d1*base()+d0,v,base()*base()*base()), (v+base())*h+l == q*base()+t, 0 <= t < base(),
    ensures ({ let d = d1*base()+d0; let s = base()*base(); let r = (h*base()+l)*base()+low-(q+1)*d;
        -d <= r && t*base()-s <= r && (r < s-d || r < t*base()) && 0 <= q < base() }),
{
    let b = base(); let d = d1*b+d0; let s = b*b; let u = h*b+l;
    let r = u*b+low-(q+1)*d;
    let k = b*b*b-(v+b)*d;
    let x = s-d;
    assert(h <= d1) by(nonlinear_arith) requires h*b+l < d1*b+d0, 0 <= l, d0 < b, b > 0;
    assert(s <= 2*d && d < s) by(nonlinear_arith) requires b <= 2*d1, d1 <= b-1, 0 <= d0 < b, d == d1*b+d0, s == b*b, b > 0;
    assert(1 <= k <= d) by(nonlinear_arith) requires (v+b)*d < b*b*b <= (v+b+1)*d, k == b*b*b-(v+b)*d;
    assert(k <= b*x) by(nonlinear_arith) requires k == b*b*b-(v+b)*d, 0 <= v, d > 0, x == b*b-d;
    pair_identity(b,h,l,low,d,v+b,q,t);
    assert(0 <= h*k) by(nonlinear_arith) requires 0 <= h, 1 <= k;
    assert(0 <= l*x) by(nonlinear_arith) requires 0 <= l, 0 < x;
    assert(0 <= low*b <= (b-1)*b) by(nonlinear_arith) requires 0 <= low <= b-1, b > 0;
    assert(0 <= t*d) by(nonlinear_arith) requires 0 <= t, 0 < d;
    assert(-d <= r) by(nonlinear_arith) requires b*r >= -b*d, b > 0;
    assert(t*b-s <= r) by(nonlinear_arith)
        requires b*r >= t*d-b*d, 0 <= t < b, 0 < d < s, s == b*b, b > 0;
    if r >= x && r >= t*b {
        // b * max >= x*x/b + t*d, scaled by b to stay in the integers.
        assert(s*r >= x*x+t*b*d) by(nonlinear_arith) requires r >= x, r >= t*b, x == s-d, 0 < d < s;
        assert(b*(h*k+l*x+low*b-b*d) >= x*x) by(nonlinear_arith)
            requires s*r >= x*x+t*b*d, b*r == h*k+l*x+low*b+t*d-b*d, s == b*b;
        assert(b*(h*k+l*x+(b-1)*b-b*d) >= x*x) by(nonlinear_arith)
            requires b*(h*k+l*x+low*b-b*d) >= x*x, low*b <= (b-1)*b, b > 0;
        upper(h,l,d1,d0,k);
    }
    assert(0 <= q) by(nonlinear_arith) requires (v+b)*h+l == q*b+t, t < b, 0 <= h, 0 <= l, 0 <= v, b > 0;
    if h < d1 {
        assert((v+b)*d1 < b*b) by(nonlinear_arith) requires (v+b)*(d1*b+d0) < b*b*b, 0 <= v, 0 <= d0, b > 0;
        assert(q < b) by(nonlinear_arith) requires (v+b)*d1 < b*b, (v+b)*h+l == q*b+t, 0 <= t, h <= d1-1, 0 <= v, l < b, b > 0;
    } else {
        assert(l < d0);
        assert((v+b)*d1+l < b*b) by(nonlinear_arith) requires (v+b)*(d1*b+d0) < b*b*b, 0 <= v, 0 <= l < d0, b > 0;
        assert(q < b) by(nonlinear_arith) requires (v+b)*d1+l < b*b, (v+b)*d1+l == q*b+t, 0 <= t, b > 0;
    }
}

proof fn difference(b:int, x:int, w:int)
    ensures x*x-((b*b-x-b+w)*(b*b-x)+b*((b-w-1)*x+(b-1)*b-b*(b*b-x))) == w*(b*x-b*b+x)+b*b,
{
    let a = b*b;
    assert((a-x-b+w)*(a-x) == a*a-2*(a*x)+x*x-b*a+b*x+w*a-w*x) by(nonlinear_arith);
    assert(b*((b-w-1)*x) == a*x-w*(b*x)-b*x) by(nonlinear_arith) requires a == b*b;
    assert(b*((b-1)*b) == b*a-a) by(nonlinear_arith) requires a == b*b;
    assert(b*(b*(a-x)) == a*a-a*x) by(nonlinear_arith) requires a == b*b;
    assert(b*((b-w-1)*x+(b-1)*b-b*(a-x)) == b*((b-w-1)*x)+b*((b-1)*b)-b*(b*(a-x))) by(nonlinear_arith);
    assert(w*(b*x-a+x) == w*(b*x)-w*a+w*x) by(nonlinear_arith);
}

proof fn upper(h:int, l:int, d1:int, d0:int, k:int)
    requires base() <= 2*d1, d1 < base(), 0 <= d0 < base(), 0 <= h <= d1, 0 <= l < base(),
        h*base()+l < d1*base()+d0,
        ({ let b=base(); let d = d1*b+d0; let x = b*b-d; 1 <= k <= d && k <= b*x }),
    ensures ({ let b = base(); let d = d1*b+d0; let x = b*b-d; b*(h*k+l*x+(b-1)*b-b*d) < x*x }),
{
    let b = base(); let d = d1*b+d0; let x = b*b-d; let s=b*b;
    assert(x > 0) by(nonlinear_arith) requires d1 <= b-1, d0 < b, x == b*b-(d1*b+d0), b > 0;
    if h < d1 {
        assert(h*k <= (d1-1)*d) by(nonlinear_arith) requires 0 <= h <= d1-1, 1 <= k <= d;
        assert(l*x <= (b-1)*x) by(nonlinear_arith) requires l <= b-1, x > 0;
        assert(b*(h*k+l*x+(b-1)*b-b*d) <= b*((d1-1)*d+(b-1)*x+(b-1)*b-b*d)) by(nonlinear_arith)
            requires h*k <= (d1-1)*d, l*x <= (b-1)*x, b > 0;
        assert(b*((d1-1)*d+(b-1)*x+(b-1)*b-b*d) < x*x) by(nonlinear_arith)
            requires d == d1*b+d0, x == b*b-d, 0 <= d0, d > 0, b > 0;
    } else {
        let w = b-d0;
        assert(l*x <= (d0-1)*x) by(nonlinear_arith) requires l <= d0-1, x > 0;
        if x >= b {
            assert(h*k <= d1*d) by(nonlinear_arith) requires 0 <= h == d1, 1 <= k <= d;
            assert(b*(h*k+l*x+(b-1)*b-b*d) <= b*(d1*d+(d0-1)*x+(b-1)*b-b*d)) by(nonlinear_arith)
                requires h*k <= d1*d, l*x <= (d0-1)*x, b > 0;
            assert(b*(d1*d) == (d-d0)*d) by(nonlinear_arith) requires d == d1*b+d0;
            assert((d-d0)*d == (b*b-x-b+w)*(b*b-x));
            assert(b*(d1*d+(d0-1)*x+(b-1)*b-b*d) == b*(d1*d)+b*((d0-1)*x+(b-1)*b-b*d)) by(nonlinear_arith);
            assert(b*((d0-1)*x+(b-1)*b-b*d) == b*((b-w-1)*x+(b-1)*b-b*(b*b-x)));
            difference(b,x,w);
            assert(w*(b*x-b*b+x) >= 0) by(nonlinear_arith) requires w >= 1, x >= b, b > 0;
        } else {
            // The high word is all ones, and k is small.
            assert(d1 == b-1) by(nonlinear_arith) requires d1 <= b-1, b*b-(d1*b+d0) < b, d0 < b, b > 0;
            assert(d0 == b-x) by(nonlinear_arith) requires x == b*b-(d1*b+d0), d1 == b-1;
            assert(h*k <= (b-1)*(b*x)) by(nonlinear_arith) requires h == b-1, k <= b*x, b > 1;
            let y = (b-1)*(b*x)+(d0-1)*x+(b-1)*b-b*d;
            assert(y == (b-x-1)*(x-b*b)-b) by(nonlinear_arith)
                requires y == (b-1)*(b*x)+(d0-1)*x+(b-1)*b-b*d, d0 == b-x, d == b*b-x;
            assert((b-x-1)*(x-b*b) <= 0) by(nonlinear_arith) requires 0 < x < b;
            assert(b*(h*k+l*x+(b-1)*b-b*d) < x*x) by(nonlinear_arith)
                requires h*k+l*x+(b-1)*b-b*d < 0, b > 0;
        }
    }
}

pub open spec fn pow31()->int {2147483648int}
/// First seed: 2^19 - 768 over the top nine bits.
pub proof fn seed(d9:int, d40:int, v0:int)
    requires 256 <= d9 < 512, d9*pow31() < d40 <= (d9+1)*pow31(), v0 == 523520int/d9,
    ensures 1023 <= v0 <= 2045, -1279*pow31() <= 1125899906842624-v0*d40 <= 1279*pow31(),
        0 < v0*d40 < 2251799813685248,
{
    let r = 523520int%d9;
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(523520,d9);
    assert(d9*v0 == 523520-r);
    assert(1023 <= v0 <= 2045) by(nonlinear_arith) requires 256 <= d9 < 512, 0 <= r < d9, d9*v0 == 523520-r;
    assert(v0*(d9*pow31()) <= v0*d40 <= v0*((d9+1)*pow31())) by(nonlinear_arith)
        requires d9*pow31() < d40 <= (d9+1)*pow31(), v0 >= 0;
    assert(v0*(d9*pow31()) == (523520-r)*pow31()) by(nonlinear_arith) requires d9*v0 == 523520-r;
    assert(v0*((d9+1)*pow31()) == (523520-r+v0)*pow31()) by(nonlinear_arith) requires d9*v0 == 523520-r;
}

/// The first Newton step leaves e = 2^60 - v1 d40 positive and below 2^43.
pub proof fn first(v0:int, d40:int, f:int, v1:int)
    requires 1023 <= v0 <= 2045, 549755813888 < d40 <= 1099511627776,
        -1279*pow31() <= 1125899906842624-v0*d40 <= 1279*pow31(), 0 < v0*d40 < 2251799813685248,
        f == (v0*v0*d40)/1099511627776, v1 == 2048*v0-f-1,
    ensures 0 <= f < 2048*v0, 0 <= v1 < 2097152, 0 < 1152921504606846976-v1*d40 <= 7960795938816,
{
    let e = 1125899906842624-v0*d40; let g = 1099511627776int;
    let r = (v0*v0*d40)%g;
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(v0*v0*d40,g);
    let e1 = 1152921504606846976-v1*d40;
    assert(v0*v0*d40 == v0*(v0*d40)) by(nonlinear_arith);
    assert(0 <= v0*(v0*d40) < v0*2251799813685248) by(nonlinear_arith) requires 0 < v0, 0 < v0*d40 < 2251799813685248;
    assert(0 <= f < 2048*v0) by(nonlinear_arith) requires 0 <= g*f+r < v0*2251799813685248, 0 <= r < g, g == 1099511627776int, v0>0;
    // e1 g = e^2 + (g - r) d40.
    assert(e*e == 1125899906842624*1125899906842624-2*1125899906842624*(v0*d40)+(v0*d40)*(v0*d40)) by(nonlinear_arith) requires e == 1125899906842624-v0*d40;
    assert((v0*d40)*(v0*d40) == (g*f+r)*d40) by(nonlinear_arith) requires v0*(v0*d40) == g*f+r;
    assert(v1*d40 == 2048*(v0*d40)-f*d40-d40) by(nonlinear_arith) requires v1 == 2048*v0-f-1;
    assert((g*f+r)*d40 == g*(f*d40)+r*d40) by(nonlinear_arith);
    let y = v0*d40;
    assert(1099511627776*e1 == 1267650600228229401496703205376-1099511627776*(v1*d40));
    assert(e*e == 1267650600228229401496703205376-2251799813685248*y+y*y);
    assert(y*y == 1099511627776*(f*d40)+r*d40);
    assert(g*e1 == e*e+g*d40-r*d40);
    assert(0 <= e*e <= (1279*pow31())*(1279*pow31())) by(nonlinear_arith) requires -1279*pow31() <= e <= 1279*pow31();
    assert(0 < g*d40-r*d40 <= g*d40) by(nonlinear_arith) requires 0 <= r < g, d40 > 0;
    assert(0 < e1);
    assert((1279*pow31())*(1279*pow31()) == 7543985068070276656267264int) by(compute_only);
    assert(e1 <= 7960795938816);
    assert(0 <= v1);
    assert(v1 < 2097152) by(nonlinear_arith) requires v1*d40 < 1152921504606846976, 549755813888 < d40;
}

pub open spec fn two97()->int {158456325028528675187087900672int}
/// The second step leaves e2 = 2^97 - v2 d.
pub proof fn second(d:int, d40:int, v1:int, g:int, v2:int)
    requires 9223372036854775808 <= d < base(), 549755813888 < d40 <= 1099511627776,
        0 < d40*16777216-d <= 16777216,
        0 <= v1 < 2097152, 0 < 1152921504606846976-v1*d40 <= 7960795938816,
        g == (v1*(1152921504606846976-v1*d40))/140737488355328, v2 == 8192*v1+g,
    ensures 0 <= v2 <= 17179869184, 0 < two97()-v2*d <= d+7900000000000000000,
        0 <= v1*(1152921504606846976-v1*d40) < base(),
{
    let e = 1152921504606846976-v1*d40; let h = 140737488355328int; let r = (v1*e)%h;
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(v1*e,h);
    assert(0 <= v1*e <= 2097151*7960795938816) by(nonlinear_arith) requires 0 <= v1 <= 2097151, 0 < e <= 7960795938816;
    assert(g >= 0);
    let c = d40*16777216-d; let k = 16777216int;
    // h (2^73 - v2 d40) = e^2 + r d40.
    assert(v2*d40 == 8192*(v1*d40)+g*d40) by(nonlinear_arith) requires v2 == 8192*v1+g;
    assert((v1*e)*d40 == (1152921504606846976-e)*e) by(nonlinear_arith) requires e == 1152921504606846976-v1*d40;
    assert((v1*e)*d40 == h*(g*d40)+r*d40) by(nonlinear_arith) requires v1*e == h*g+r;
    assert((1152921504606846976-e)*e == 1152921504606846976*e-e*e) by(nonlinear_arith);
    let s = 9444732965739290427392int-v2*d40;
    assert(h*s == e*e+r*d40);
    assert(0 < e*e <= 7960795938816*7960795938816) by(nonlinear_arith) requires 0 < e <= 7960795938816;
    assert(0 <= r*d40 <= h*d40) by(nonlinear_arith) requires 0 <= r < h, d40 > 0;
    assert(0 < s <= d40+450400000000);
    assert(v2*d == k*(v2*d40)-v2*c) by(nonlinear_arith) requires c == d40*k-d;
    assert(0 <= v2);
    assert(0 <= v2*c) by(nonlinear_arith) requires 0 <= v2, c > 0;
    assert(v2 <= 17179869184) by(nonlinear_arith) requires v2*d40 < 9444732965739290427392, d40 > 549755813888;
    assert(v2*c <= 17179869184*16777216) by(nonlinear_arith) requires 0 <= v2 <= 17179869184, 0 < c <= 16777216;
}

/// The third step is at most one low.
pub proof fn third(d:int, v2:int, e:int, g:int, v:int)
    requires 9223372036854775808 <= d < base(), 0 <= v2 <= 17179869184,
        0 < two97()-v2*d <= d+7900000000000000000, e == (two97()-v2*d)/2,
        g == (v2*e)/36893488147419103232, v == pow31()*v2+g,
    ensures v*d < base()*base() <= (v+2)*d, base() <= v < 2*base(), 0 <= e < base(), 0 <= g < base(),
{
    let b = base(); let e2 = two97()-v2*d; let p = e2%2; let h = 36893488147419103232int; let r = (v2*e)%h;
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(v2*e,h);
    assert(e2 == 2*e+p);
    assert(0 <= v2*e <= 17179869184*(b-1)) by(nonlinear_arith) requires 0 <= v2 <= 17179869184, 0 <= e <= b-1;
    assert((v2*e)*d == (two97()-e2)*e) by(nonlinear_arith) requires e2 == two97()-v2*d;
    assert((v2*e)*d == h*(g*d)+r*d) by(nonlinear_arith) requires v2*e == h*g+r;
    assert((two97()-e2)*e == two97()*e-e2*e) by(nonlinear_arith);
    assert(v*d == pow31()*(v2*d)+g*d) by(nonlinear_arith) requires v == pow31()*v2+g;
    let s = b*b-v*d;
    assert(b*b == pow31()*two97());
    assert(s == pow31()*e2-g*d);
    assert(h*(g*d) == two97()*e-e2*e-r*d);
    assert(h*(pow31()*e2) == two97()*e+h*pow31()*p) by(nonlinear_arith)
        requires e2 == 2*e+p, h == 36893488147419103232, 2*(h*pow31()) == two97();
    assert(h*s == h*pow31()*p+e2*e+r*d);
    assert(0 <= e2*e) by(nonlinear_arith) requires 0 < e2, 0 <= e;
    if p == 0 { assert(e2*e > 0) by(nonlinear_arith) requires e2 > 0, e > 0; }
    assert(0 <= r*d <= h*d) by(nonlinear_arith) requires 0 <= r < h, d > 0;
    assert(s > 0);
    let m = d+7900000000000000000;
    assert(2*(e2*e) <= m*m) by(nonlinear_arith) requires 0 < e2 <= m, 0 <= 2*e <= e2;
    assert(m*m <= 2*h*(d-4294967296)) by(nonlinear_arith)
        requires m == d+7900000000000000000, 9223372036854775808 <= d <= 18446744073709551615, h == 36893488147419103232int;
    assert(s <= 2*d);
    assert((v+2)*d == v*d+2*d) by(nonlinear_arith);
    // Without the last truncation the error stays below 2^64.
    assert(h*(b*b-v*d)-r*d <= h*(b-1));
    if v < b {
        assert(v*d <= (b-1)*d) by(nonlinear_arith) requires v <= b-1, d > 0;
        assert(false) by(nonlinear_arith)
            requires v <= b-1, h*(b*b-v*d)-r*d <= h*(b-1), 0 <= r < h, 0 < d <= b-1, h > 0, b > 0;
    }
    assert(v < 2*b) by(nonlinear_arith) requires v*d < b*b, 2*d >= b, b > 0;
}

pub proof fn last(d:int, v:int, t:int)
    requires 9223372036854775808 <= d < base(), v*d < base()*base() <= (v+2)*d,
        base() <= v < 2*base(), t == (v-base())*d+d,
    ensures 0 <= t < base()*base(), ({ let n = t/base()+d;
        (n == base() && inverts(d,v-base(),base()*base())) ||
        (n == base()-1 && v+1 < 2*base() && inverts(d,v+1-base(),base()*base())) }),
{
    let b = base();
    assert(t == (v+1)*d-b*d) by(nonlinear_arith) requires t == (v-b)*d+d;
    assert((v+2)*d == (v+1)*d+d) by(nonlinear_arith);
    assert((v+1)*d == v*d+d) by(nonlinear_arith);
    assert(0 <= (v-b)*d) by(nonlinear_arith) requires v >= b, d > 0;
    if (v+1)*d >= b*b {
        let r = (v+1)*d-b*b;
        assert(t == (b-d)*b+r) by(nonlinear_arith) requires t == (v+1)*d-b*d, r == (v+1)*d-b*b;
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(t,b,b-d,r);
    } else {
        let r = (v+1)*d-b*b+b;
        assert(t == (b-1-d)*b+r) by(nonlinear_arith) requires t == (v+1)*d-b*d, r == (v+1)*d-b*b+b;
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(t,b,b-1-d,r);
        assert(v+1 < 2*b) by(nonlinear_arith) requires (v+1)*d < b*b, 2*d >= b, b > 0;
    }
}

pub open spec fn seeds(t: [u16; 256]) -> bool { forall|i: int| 0 <= i < 256 ==> t[i] == 523520int/(256+i) }

pub proof fn signs(x: int, y: int)
    ensures (-x)*y == -(x*y),
{ assert((-x)*y == -(x*y)) by(nonlinear_arith); }

pub proof fn spread(p: int, x: int, w: int, d: int)
    ensures (p+x*w)*d == p*d+(x*d)*w,
{ assert((p+x*w)*d == p*d+(x*d)*w) by(nonlinear_arith); }

pub proof fn fields(d: u64)
    requires d >= 9223372036854775808,
    ensures 256 <= d >> 55 < 512, (d >> 55)*2147483648 < (d >> 24)+1 <= ((d >> 55)+1)*2147483648,
        549755813888 < (d >> 24)+1 <= 1099511627776, 0 < ((d >> 24)+1)*16777216-d <= 16777216,
        d & 1 == 0 || d & 1 == 1, (d >> 1) == d/2, d & 1 == d%2,
{
    assert(256 <= d >> 55 < 512 && (d >> 55) == d/36028797018963968 && (d >> 24) == d/16777216
        && (d >> 1) == d/2 && d & 1 == d%2) by(bit_vector) requires d >= 9223372036854775808;
}

pub proof fn first_words(v0: u64, d40: u64)
    requires 1023 <= v0 <= 2045, 0 < v0*d40 < 2251799813685248,
    ensures v0 << 11 == 2048*v0, 0 <= v0*v0 < 4194304, 0 <= v0*v0*d40 < 4611686018427387904,
        ((v0*v0*d40) as u64) >> 40 == (v0*v0*d40)/1099511627776,
{
    assert(v0 << 11 == 2048*v0) by(bit_vector) requires v0 <= 2045;
    assert(0 <= v0*v0 < 4194304) by(nonlinear_arith) requires 0 <= v0 <= 2045;
    assert(v0*v0*d40 == v0*(v0*d40)) by(nonlinear_arith);
    assert(0 <= v0*(v0*d40) < 4611686018427387904) by(nonlinear_arith)
        requires 0 <= v0 <= 2045, 0 < v0*d40 < 2251799813685248;
    let x = (v0*v0*d40) as u64;
    assert(x >> 40 == x/1099511627776) by(bit_vector);
}

pub proof fn second_words(v1: u64, d40: u64)
    requires v1 < 2097152, 0 < 1152921504606846976-v1*d40, 0 <= v1*(1152921504606846976-v1*d40) < base(),
    ensures v1 << 13 == 8192*v1, 1u64 << 60 == 1152921504606846976, 0 <= v1*d40,
        ((v1*(1152921504606846976-v1*d40)) as u64) >> 47 == (v1*(1152921504606846976-v1*d40))/140737488355328,
{
    assert(v1 << 13 == 8192*v1) by(bit_vector) requires v1 < 2097152;
    assert(1u64 << 60 == 1152921504606846976) by(bit_vector);
    assert(0 <= v1*d40) by(nonlinear_arith) requires 0 <= v1, 0 <= d40;
    let x = (v1*(1152921504606846976-v1*d40)) as u64;
    assert(x >> 47 == x/140737488355328) by(bit_vector);
}

/// The word e is half of 2^97 - v2 d, rounded down.
pub proof fn residual(d: u64, v2: u64, odd: u64, d63: u64, e: u64)
    requires d >= 9223372036854775808, 0 < two97()-v2*d <= d+7900000000000000000, odd == d%2,
        d63 == d/2+odd,
        e == vstd::wrapping::u64_specs::wrapping_sub((v2 >> 1) & vstd::wrapping::u64_specs::wrapping_sub(0,odd),
            vstd::wrapping::u64_specs::wrapping_mul(v2,d63)),
    ensures e == (two97()-v2*d)/2,
{
    let x = (v2 >> 1) & vstd::wrapping::u64_specs::wrapping_sub(0,odd);
    assert(v2 >> 1 == v2/2) by(bit_vector);
    let y = v2 >> 1;
    assert(y & 0u64 == 0) by(bit_vector);
    assert(y & 18446744073709551615u64 == y) by(bit_vector);
    assert(x == if odd == 1 { v2/2 } else { 0 });
    let b = base(); let p = v2*d63;
    lemma_fundamental_div_mod(p,b);
    let r = (two97()-v2*d)/2;
    assert(2*(v2*d63) == v2*d+v2*odd) by(nonlinear_arith) requires 2*d63 == d+odd;
    assert(v2*odd == if odd == 1 { v2 as int } else { 0int }) by(nonlinear_arith) requires odd == 0 || odd == 1;
    assert(r == two97()/2+x-p);
    assert(two97()/2 == 4294967296*b);
    let j = if x-p%b < 0 { p/b-4294967296+1 } else { p/b-4294967296 };
    assert(e == r+j*b) by(nonlinear_arith)
        requires r == 4294967296*b+x-p, p == b*(p/b)+p%b,
            e == (if x-p%b < 0 { x-p%b+b } else { x-p%b }),
            j == (if x-p%b < 0 { p/b-4294967296+1 } else { p/b-4294967296 });
    wrapped(r,e as int,j,b);
}

pub proof fn third_words(v2: u64, e: u64, v: int)
    requires v2 <= 17179869184, base() <= v < 2*base(), v == pow31()*v2+(v2*e)/36893488147419103232,
        0 <= (v2*e)/36893488147419103232 < base(),
    ensures 0 <= v2*e < 340282366920938463463374607431768211456,
        vstd::wrapping::u64_specs::wrapping_add(v2 << 31,((v2 as u128*e as u128) as u128 >> 65) as u64) == v-base(),
{
    product(v2 as int,e as int,base());
    let x = (v2 as u128*e as u128) as u128;
    assert((x >> 65) as u64 == x/36893488147419103232) by(bit_vector);
    let w = v2 as u128;
    assert(v2 << 31 == (w*2147483648)%18446744073709551616) by(bit_vector) requires v2 <= 17179869184, w == v2 as u128;
    let s = pow31()*v2;
    lemma_fundamental_div_mod(s,base());
    let g = (v2*e)/36893488147419103232;
    assert(0 <= s/base() <= 2);
    assert(v2*e <= 17179869184*18446744073709551615) by(nonlinear_arith)
        requires 0 <= v2 <= 17179869184, 0 <= e <= 18446744073709551615;
    assert(g < 17179869184);
}

/// Adding d0 to V d1 modulo 2^64 carries exactly when it reaches 2^128.
/// Two corrections then bring V d1 + d0 below 2^128 again.
pub proof fn low_product(v: int, d1: int, d0: int, p: int)
    requires inverts(d1,v,base()*base()), base() <= 2*d1, d1 < base(), 0 <= v < base(),
        0 <= d0 < base(), p == (d1*v)%base(),
    ensures p == (v+base())*d1-base()*base()+base(), base()-d1 <= p,
{
    let b = base();
    let k = (v+b)*d1-b*b+b;
    assert((v+b+1)*d1 == (v+b)*d1+d1) by(nonlinear_arith);
    assert(d1*v == (b-1-d1)*b+k) by(nonlinear_arith) requires k == (v+b)*d1-b*b+b;
    lemma_fundamental_div_mod_converse(d1*v,b,b-1-d1,k);
}

/// The low product joins below the high one.
pub proof fn high_product(v: int, d1: int, d0: int, p: int)
    requires p == (v+base())*d1+d0-base()*base()+base(),
    ensures (v+base())*(d1*base()+d0) == base()*base()*base()-base()*base()+p*base()+v*d0,
{
    let b = base();
    assert((v+b)*(d1*b+d0) == ((v+b)*d1)*b+v*d0+b*d0) by(nonlinear_arith);
    assert(((v+b)*d1)*b == (p-d0+b*b-b)*b);
    assert((p-d0+b*b-b)*b == p*b-d0*b+b*b*b-b*b) by(nonlinear_arith);
    assert(b*d0 == d0*b) by(nonlinear_arith);
}

/// The last carry of the pair inverse shows how far V is above the floor.
pub proof fn finish(v: int, d1: int, d0: int, p: int, t: int)
    requires base() <= 2*d1, d1 < base(), 0 <= d0 < base(), 0 <= v < base(), t == v*d0,
        p == (v+base())*d1+d0-base()*base()+base(), base()-d1 <= p < base(),
    ensures ({ let (b,d) = (base(),d1*base()+d0);
        let x = p*b+t-b*b;
        d < b*b && (x < 0 ==> inverts(d,v,b*b*b))
            && (0 <= x < d ==> v >= 1 && inverts(d,v-1,b*b*b))
            && (d <= x ==> v >= 2 && inverts(d,v-2,b*b*b)) }),
{
    let (b,d) = (base(),d1*base()+d0);
    high_product(v,d1,d0,p);
    assert((v+b+1)*d == (v+b)*d+d) by(nonlinear_arith);
    assert((v+b-1)*d == (v+b)*d-d) by(nonlinear_arith);
    assert((v+b-2)*d == (v+b)*d-2*d) by(nonlinear_arith);
    assert(p*b >= (b-d1)*b) by(nonlinear_arith) requires b-d1 <= p, b > 0;
    assert((b-d1)*b == b*b-d1*b) by(nonlinear_arith);
    assert(d1*b == b*d1) by(nonlinear_arith);
    assert(0 <= t) by(nonlinear_arith) requires t == v*d0, 0 <= v, 0 <= d0;
    product(v,d0,b);
    assert(p*b <= (b-1)*b) by(nonlinear_arith) requires p <= b-1, b > 0;
    let x = p*b+t-b*b;
    assert(b*d < b*b*b && b*d+d < b*b*b+d) by(nonlinear_arith) requires d < b*b, b > 0;
    if x >= 0 && v == 0 { assert((v+b)*d == b*d); }
    if x >= d && v < 2 { assert((v+b)*d == b*d+v*d) by(nonlinear_arith); assert(v*d <= d) by(nonlinear_arith) requires v <= 1, d >= 0; }
}

/// Modulo m, the residual only needs low words.
pub proof fn low_residual(x: int, q: int, d: int, m: int) -> (j: int)
    requires m > 0,
    ensures (q*d)%m == q*d-j*m, 0 <= (q*d)%m < m,
{
    lemma_fundamental_div_mod(q*d,m);
    assert(m*((q*d)/m) == ((q*d)/m)*m) by(nonlinear_arith);
    (q*d)/m
}

/// Subtract the first corrections of the pair inverse, n in all.
pub proof fn corrected(v: int, d1: int, d0: int, n: int, p: int, carry: bool, z: int, r: int)
    requires inverts(d1,v,base()*base()), base() <= 2*d1, d1 < base(), 0 <= v < base(), 0 <= d0 < base(),
        0 <= p < base(), 0 <= z < base(), 0 <= r < base(),
        (v+base())*d1-base()*base()+base()+d0 == p+bit(carry)*base(),
        base()-d1 <= (v+base())*d1-base()*base()+base(),
        n == if !carry { 0int } else if p >= d1 { 2int } else { 1int },
        z == v-n || z == v-n+base(),
        ({ let c = if n == 0 { 0 } else if n == 1 { d1 } else { 2*d1 };
            r == p-c || r == p-c+base() || r == p-c+2*base() }),
    ensures z == v-n, r == (z+base())*d1+d0-base()*base()+base(), base()-d1 <= r,
{
    let b = base();
    assert((v-n+b)*d1 == (v+b)*d1-n*d1) by(nonlinear_arith);
    assert(n*d1 == if n == 0 { 0 } else if n == 1 { d1 } else { 2*d1 }) by(nonlinear_arith)
        requires n == 0 || n == 1 || n == 2;
    if n > 0 {
        // V d1 + d0 is at least 2^128, and then V is not 2^64.
        assert(v >= n) by(nonlinear_arith)
            requires (v+b)*d1+d0 >= b*b+(if n == 2 { d1 } else { 0int }), 0 <= v, n == 1 || n == 2, d1 <= b-1, d0 < b, b > 0;
    }
}

/// Both words of the estimate fit, so the wrapping sum is exact.
pub proof fn estimate_fits(q: int, t: int, m: int)
    requires 0 <= q < m, 0 <= t < m,
    ensures 0 <= q*m+t < m*m, (q*m+t)/m == q, (q*m+t)%m == t,
{
    assert(0 <= q*m+t < m*m) by(nonlinear_arith) requires 0 <= q <= m-1, 0 <= t < m;
    lemma_fundamental_div_mod_converse(q*m+t,m,q,t);
}

/// Low word of u B + low - (q + 1) d, where q + 1 may wrap to zero.
pub proof fn word_residual(u: int, low: int, q: int, next: int, d: int, x: int)
    requires 0 <= q < base(), next == if q+1 == base() { 0 } else { q+1 },
        x == (if low-(next*d)%base() < 0 { low-(next*d)%base()+base() } else { low-(next*d)%base() }),
        0 <= low < base(), 0 <= d < base(), -base() < u*base()+low-(q+1)*d < base(),
    ensures x == if u*base()+low-(q+1)*d < 0 { u*base()+low-(q+1)*d+base() } else { u*base()+low-(q+1)*d },
{
    let b = base();
    let j = low_residual(low,next,d,b);
    let r = u*b+low-(q+1)*d;
    let c = if low-(next*d)%b < 0 { 1int } else { 0int };
    if next == 0 {
        assert(next*d == 0) by(nonlinear_arith) requires next == 0;
        assert((q+1)*d == d*b) by(nonlinear_arith) requires q+1 == b;
        assert(x == r+(j+c-u+d)*b) by(nonlinear_arith) requires x == low-(0-j*b)+c*b, r == u*b+low-d*b;
        wrapped(r,x,j+c-u+d,b);
    } else {
        assert(x == r+(j+c-u)*b) by(nonlinear_arith) requires x == low-((q+1)*d-j*b)+c*b, r == u*b+low-(q+1)*d;
        wrapped(r,x,j+c-u,b);
    }
}

/// Dividing with quotient q or its neighbors.
pub proof fn neighbors(n: int, q: int, d: int)
    ensures n-q*d == n-(q+1)*d+d, n-(q+2)*d == n-(q+1)*d-d,
{
    assert(n-q*d == n-(q+1)*d+d) by(nonlinear_arith);
    assert(n-(q+2)*d == n-(q+1)*d-d) by(nonlinear_arith);
}

/// A proper remainder bounds the quotient.
pub proof fn small_quotient(u: int, low: int, d: int, q: int, r: int, b: int)
    requires u*b+low == q*d+r, 0 <= u < d, 0 <= low < b, 0 <= r < d,
    ensures 0 <= q < b,
{
    assert(0 <= u*b <= d*b-b) by(nonlinear_arith) requires 0 <= u <= d-1, 0 < b;
    if q < 0 { assert(q*d <= -d) by(nonlinear_arith) requires q <= -1, 0 < d; }
    if q >= b { assert(q*d >= d*b) by(nonlinear_arith) requires q >= b, 0 < d; }
}

/// Two words minus the digit times two words, modulo 2^128. The high word
/// only needs the low word of its product.
pub proof fn pair_residual(h: int, l: int, low: int, q: int, d1: int, d0: int, r1: int, x: int)
    requires 0 <= l < base(), 0 <= low < base(), 0 <= q < base(), 0 <= d1 < base(), 0 <= d0 < base(),
        r1 == (if l-(q*d1)%base() < 0 { l-(q*d1)%base()+base() } else { l-(q*d1)%base() }),
        ({ let m = base()*base(); let d = d1*base()+d0;
            let y = if r1*base()+low-d0*q < 0 { r1*base()+low-d0*q+m } else { r1*base()+low-d0*q };
            let r = (h*base()+l)*base()+low-(q+1)*d;
            x == (if y-d < 0 { y-d+m } else { y-d }) && -m < r < m && 0 <= x < m }),
    ensures ({ let m = base()*base(); let r = (h*base()+l)*base()+low-(q+1)*(d1*base()+d0);
        x == if r < 0 { r+m } else { r } }),
{
    let b = base(); let m = b*b; let d = d1*b+d0;
    let j = low_residual(l,q,d1,b);
    let c = if l-(q*d1)%b < 0 { 1int } else { 0int };
    let y = if r1*b+low-d0*q < 0 { r1*b+low-d0*q+m } else { r1*b+low-d0*q };
    let k = (if r1*b+low-d0*q < 0 { 1int } else { 0int })+(if y-d < 0 { 1int } else { 0int });
    let r = (h*b+l)*b+low-(q+1)*d;
    assert(r1 == l-q*d1+(j+c)*b);
    assert((l-q*d1+(j+c)*b)*b == l*b-(q*d1)*b+(j+c)*m) by(nonlinear_arith) requires m == b*b;
    assert((q+1)*d == (q*d1)*b+d0*q+d) by(nonlinear_arith) requires d == d1*b+d0;
    assert((h*b+l)*b == h*m+l*b) by(nonlinear_arith) requires m == b*b;
    assert(x == r1*b+low-d0*q-d+k*m);
    assert(x == r+(j+c)*m+k*m-h*m);
    assert((j+c)*m+k*m-h*m == (j+c+k-h)*m) by(nonlinear_arith);
    wrapped(r,x,j+c+k-h,m);
}

/// Comparing high words compares with a multiple of 2^64.
pub proof fn high_word(x: int, t: int)
    requires 0 <= x,
    ensures (x/base() >= t) == (x >= t*base()),
{
    lemma_fundamental_div_mod(x,base());
}

pub proof fn leading<const N: usize>(a: [u64; N], len: int)
    requires 2 <= len <= N,
    ensures value(a,len) == value(a,len-2)+(a[len-1]*base()+a[len-2])*weight(len-2),
        weight(len) == base()*base()*weight(len-2), weight(len-1) == base()*weight(len-2),
{
    let (x,y,w) = (a[len-1] as int,a[len-2] as int,weight(len-2));
    assert(value(a,len) == value(a,len-1)+x*weight(len-1));
    assert(value(a,len-1) == value(a,len-2)+y*w);
    assert(y*w+x*(w*base()) == (x*base()+y)*w) by(nonlinear_arith);
    assert((w*base())*base() == base()*base()*w) by(nonlinear_arith);
}

/// The dividend of one step, with its three leading limbs apart.
pub proof fn dividend<const N: usize>(rem: [u64; N], next: u64, len: int)
    requires 2 <= len <= N,
    ensures brought(rem,next,len+1) == brought(rem,next,len-2)
        +((rem[len-1]*base()+rem[len-2])*base()+(if len == 2 { next } else { rem[len-3] }))*weight(len-2),
{
    let k = len-2; let w = weight(k);
    let (x,y,z) = (rem[len-1] as int,rem[len-2] as int,if len == 2 { next as int } else { rem[len-3] as int });
    bring(rem,next,k); bring(rem,next,k+1); bring(rem,next,k+2);
    leading(rem,len);
    assert(z*w+y*(base()*w)+x*(base()*base()*w) == ((x*base()+y)*base()+z)*w) by(nonlinear_arith);
}

/// A proper remainder has leading limbs at most those of the divisor.
pub proof fn leading_bound(rl: int, u: int, dl: int, top: int, w: int)
    requires rl+u*w < dl+top*w, 0 <= rl, 0 <= dl < w,
    ensures u <= top,
{
    if u > top {
        assert(u*w >= top*w+w) by(nonlinear_arith) requires u >= top+1, w > 0;
    }
}

/// Combine the leading division with the product of the digit and the
/// lower limbs.
pub proof fn combine(nl: int, n: int, q: int, r: int, top: int, dl: int, z: int, borrow: int, w: int)
    requires nl-q*dl == z-borrow*w, n == q*top+r,
    ensures nl+n*w-q*(dl+top*w) == z+(r-borrow)*w,
{
    assert(n*w == q*(top*w)+r*w) by(nonlinear_arith) requires n == q*top+r;
    assert(q*(dl+top*w) == q*dl+q*(top*w)) by(nonlinear_arith);
    assert((r-borrow)*w == r*w-borrow*w) by(nonlinear_arith);
}

/// Decide the sign of the residual from its leading words.
pub proof fn residual_sign(z: int, r: int, borrow: int, dl: int, top: int, w: int)
    requires 0 <= z < w, 0 <= dl < w, 0 <= r, 0 <= borrow < base(), 2*top >= base()*base(),
    ensures ({ let x = z+(r-borrow)*w; let d = dl+top*w;
        (x < 0) == (r < borrow) && -d <= x && (r < top ==> x < d) }),
{
    let x = z+(r-borrow)*w;
    if r < borrow {
        assert((r-borrow)*w <= -w) by(nonlinear_arith) requires r-borrow <= -1, w > 0;
        assert((r-borrow)*w >= -(top*w)) by(nonlinear_arith) requires r-borrow >= -top, w > 0;
    } else {
        assert((r-borrow)*w >= 0) by(nonlinear_arith) requires r >= borrow, w > 0;
        assert(top*w >= 0) by(nonlinear_arith) requires top >= 0, w > 0;
    }
    if r < top {
        assert((r-borrow)*w <= top*w-w) by(nonlinear_arith) requires r-borrow <= top-1, w > 0;
    }
}

/// The leading words of the residual fit when it is below the weight.
pub proof fn leading_fits(z: int, x: int, w: int, m: int)
    requires 0 <= z, z+x*w < m*w, w > 0,
    ensures x < m,
{
    if x >= m { assert(x*w >= m*w) by(nonlinear_arith) requires x >= m, w > 0; }
}

/// Adding the divisor back carries out of its length exactly once.
pub proof fn restored<const N: usize>(z: [u64; N], d: [u64; N], s: [u64; N], len: int)
    requires 2 <= len <= N,
        forall|i: int| len <= i < N ==> z[i] == 0, forall|i: int| len <= i < N ==> d[i] == 0,
        weight(len) <= value(z,len)+value(d,len),
        forall|n: int| 0 <= n <= N ==> {
            let c = #[trigger] value(z,n)+value(d,n)+bit(false)-value(s,n);
            c == 0 || c == weight(n)
        },
    ensures value(s,len) == value(z,len)+value(d,len)-weight(len),
        forall|i: int| len < i < N ==> s[i] == 0,
{
    bounded(s,len); bounded(z,len); bounded(d,len);
    assert(value(z,len)+value(d,len)+bit(false)-value(s,len) == weight(len));
    assert forall|i: int| len < i < N implies s[i] == 0 by {
        zeros(z,len,i); zeros(z,len,i+1); zeros(d,len,i); zeros(d,len,i+1);
        bounded(s,i); bounded(s,i+1); bounded(z,len);
        heavier(len,i); heavier(len,i+1);
        assert(value(z,i)+value(d,i)+bit(false)-value(s,i) == 0);
        assert(value(z,i+1)+value(d,i+1)+bit(false)-value(s,i+1) == 0);
        let (x,w) = (s[i] as int,weight(i));
        assert(x == 0) by(nonlinear_arith) requires x*w == 0, w >= 1;
    }
}

proof fn heavier(n: int, m: int)
    requires 0 <= n < m,
    ensures weight(m) >= 2*weight(n), weight(n) >= 1,
    decreases m,
{
    let w = weight(m-1);
    if n < m-1 { heavier(n,m-1); } else { positive(n); }
    assert(w*base() >= 2*w) by(nonlinear_arith) requires w >= 1;
}

pub proof fn positive(n: int)
    ensures weight(n) >= 1,
    decreases n,
{
    if n > 0 { positive(n-1); let w = weight(n-1); assert(w*base() >= 1) by(nonlinear_arith) requires w >= 1; }
}

/// The product column of one digit stays within two words.
pub proof fn digit_column(q: int, x: int, borrow: int)
    requires 0 <= q < base(), 0 <= x < base(), 0 <= borrow < base(),
    ensures 0 <= q*x+borrow <= base()*(base()-1),
        (q*x+borrow)/base() == base()-1 ==> (q*x+borrow)%base() == 0,
{
    product(q,x,base());
    lemma_fundamental_div_mod(q*x+borrow,base());
}

pub proof fn single<const N: usize>(a: [u64; N])
    requires N > 0,
    ensures value(a,1) == a[0],
{ reveal_with_fuel(value,2); reveal_with_fuel(weight,2); assert(a[0]*1 == a[0]); }

/// One more limb of the dividend less the digit times the divisor.
pub proof fn lower(p: int, d: int, z: int, limb: int, q: int, y: int, x: int, from: int, to: int, w: int)
    requires p-q*d == z-from*w, limb-q*y-from == x-to*base(),
    ensures p+limb*w-q*(d+y*w) == z+x*w-to*(w*base()),
{
    assert(q*(d+y*w) == q*d+(q*y)*w) by(nonlinear_arith);
    assert((limb-q*y-from)*w == (x-to*base())*w);
    assert((limb-q*y-from)*w == limb*w-(q*y)*w-from*w) by(nonlinear_arith);
    assert((x-to*base())*w == x*w-to*(w*base())) by(nonlinear_arith);
}

/// With the largest digit, the residual is below the divisor as well.
pub proof fn proper(n: int, rem: int, next: int, d: int, q: int, small: bool)
    requires n == rem*base()+next, 0 <= rem < d, 0 <= next < base(), small || q == base()-1,
    ensures small || n-q*d < d,
{
    let b = base();
    if !small {
        assert(rem*b <= (d-1)*b) by(nonlinear_arith) requires rem <= d-1, b > 0;
        assert((d-1)*b == b*d-b) by(nonlinear_arith);
        assert(q*d == b*d-d) by(nonlinear_arith) requires q == b-1;
    }
}

/// Wrapping the leading words adds one unit above the length.
pub proof fn shifted_back(z: int, x: int, r: int, w: int, low: bool)
    requires r == if low { x+base()*base() } else { x },
    ensures z+r*w == z+x*w+(if low { base()*base()*w } else { 0 }),
{
    assert((x+base()*base())*w == x*w+base()*base()*w) by(nonlinear_arith);
}

pub proof fn nonzero_digit(n: int, q: int, d: int)
    requires n >= 0, n-q*d < 0, d > 0, q >= 0,
    ensures q >= 1,
{ if q == 0 { assert(q*d == 0) by(nonlinear_arith) requires q == 0; } }
}
