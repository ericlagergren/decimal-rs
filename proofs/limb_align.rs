//! Proofs for exact sums and products of operands with any exponents.
use vstd::{
    arithmetic::{
        div_mod::lemma_fundamental_div_mod,
        power::{lemma_pow_positive, pow},
    },
    array::ArrayAdditionalSpecFns,
    prelude::{
        Seq, SpecAdd, SpecBitXor, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecNeg,
        SpecOrd, SpecSub, View, int, nat, verus,
    },
    slice::SliceAdditionalSpecFns,
};

use crate::{
    Rounding,
    limb_cuts::{covers_near, is_ten, sound_near, tens, units, word_powers},
    limb_loops::{ten, whole},
    limb_nearest::{away, high_part, long, outcome, power_order, reaches, rounded, side, valid},
    limb_steps::{base, bit, bounded, single, value, weight, zeros},
    limb_sums::joins,
    nearest::{Limits, Rounded},
};

verus! {
/// A quarter of the range of one limb pair.
pub open spec const HALF: int = 85070591730234615865843651857942052864;

pub open spec fn signed(neg: bool, v: int) -> int { if neg { -v } else { v } }
pub open spec fn magnitude(s: int) -> int { if s < 0 { -s } else { s } }

/// The quotient of y by d, moved off the multiples of five if the remainder
/// is nonzero.
pub open spec fn jammed(y: int, d: int) -> int { y/d+(if y%d != 0 && (y/d)%5 == 0 { 1int } else { 0 }) }

/// The tables reach the sums and products of two coefficients.
pub(crate) open spec fn fits<'a, const N: usize>(f: Limits<'a, N>) -> bool { valid(f) && f.p+3 <= f.cut.len() }

/// The exact sum of two numbers, in units of the smaller exponent.
pub open spec fn total(neg: bool, x: int, ex: int, minus: bool, y: int, ey: int) -> int {
    let e = if ex < ey { ex } else { ey };
    signed(neg,x)*pow(10,(ex-e) as nat)+signed(minus,y)*pow(10,(ey-e) as nat)
}

/// The sign and the rounded magnitude of the exact sum s. An exact zero
/// keeps a common sign, and is otherwise negative only when rounding down.
pub(crate) open spec fn settles<'a, const N: usize>(f: Limits<'a, N>, neg: bool, minus: bool, s: int, exp: int,
    r: Rounding, z: (bool, Option<Rounded<N>>)) -> bool {
    z.0 == (if s != 0 { s < 0 } else if neg == minus { neg } else { r == Rounding::Floor })
    && outcome(f,z.0,magnitude(s),exp,r,z.1)
}

/// The integer m stands for v / t: it is equal, or less than one unit away
/// and not a multiple of five.
pub open spec fn stands(m: int, v: int, t: int) -> bool {
    v == m*t || (-t < v-m*t < t && m%5 != 0)
}

pub proof fn flipped(x: u64, m: u64)
    requires m == 0 || m == 18446744073709551615u64,
    ensures x^m == if m == 0 { x as int } else { 18446744073709551615-x },
{
    assert(x^0 == x && x^18446744073709551615 == 18446744073709551615-x) by(bit_vector);
}

pub proof fn flipped_column(x: int, w: int)
    ensures (base()-1-x)*w == w*base()-w-x*w,
{ assert((base()-1-x)*w == w*base()-w-x*w) by(nonlinear_arith); }

/// Two words make one number below 2^126.
pub proof fn one_limb<const N: usize>(lo: [u64; N], hi: [u64; N])
    requires N == 1,
    ensures whole(lo,hi) == lo[0]+hi[0]*base(),
{ single(lo); single(hi); reveal_with_fuel(weight,2); }

pub proof fn one_word<const N: usize>(a: [u64; N])
    requires N > 0, forall|i: int| 1 <= i < N ==> a[i] == 0,
    ensures value(a,N as int) == a[0],
{ zeros(a,1,N as int); single(a); }

pub proof fn positive<const N: usize>(lo: [u64; N], hi: [u64; N])
    ensures whole(lo,hi) >= 0, (whole(lo,hi) == 0) == (value(lo,N as int) == 0 && value(hi,N as int) == 0),
        whole(lo,hi) < weight(N as int)*weight(N as int),
{
    bounded(lo,N as int); bounded(hi,N as int);
    let (l,h,w) = (value(lo,N as int),value(hi,N as int),weight(N as int));
    high_part(l,h,w);
    assert(l+h*w < w*w) by(nonlinear_arith) requires l < w, h <= w-1, w >= 1;
}

/// The carry between two halves cancels.
proof fn halves_joined(p0: int, p1: int, z0: int, z1: int, c0: int, c1: int, w: int)
    requires p0 == z0+c0*w, p1+c0 == z1+c1*w,
    ensures p0+p1*w == z0+z1*w+c1*(w*w),
{ assert(p0+p1*w == z0+z1*w+c1*(w*w)) by(nonlinear_arith) requires p0 == z0+c0*w, p1+c0 == z1+c1*w; }

pub proof fn added<const N: usize>(a0: [u64; N], a1: [u64; N], b0: [u64; N], b1: [u64; N], lo: [u64; N],
    hi: [u64; N], middle: bool, c: bool, subtract: bool)
    requires !subtract ==> whole(a0,a1)+whole(b0,b1) < weight(N as int)*weight(N as int),
        ({ let (n,w) = (N as int,weight(N as int));
           let (x,y) = if subtract { (w-1-value(b0,n),w-1-value(b1,n)) } else { (value(b0,n),value(b1,n)) };
           value(a0,n)+x+bit(subtract) == value(lo,n)+bit(middle)*w && value(a1,n)+y+bit(middle) == value(hi,n)+bit(c)*w }),
    ensures ({ let s = whole(a0,a1)+signed(subtract,whole(b0,b1)); let negative = subtract && !c;
        negative == (s < 0) && (negative ==> whole(lo,hi) > 0) && whole(lo,hi) == if s < 0 { s+weight(N as int)*weight(N as int) } else { s } }),
{
    let (n,w) = (N as int,weight(N as int));
    let (x,y) = if subtract { (w-1-value(b0,n),w-1-value(b1,n)) } else { (value(b0,n),value(b1,n)) };
    let (u,v) = (value(a0,n)+x+bit(subtract),value(a1,n)+y);
    halves_joined(u,v,value(lo,n),value(hi,n),bit(middle),bit(c),w);
    positive(a0,a1); positive(b0,b1); positive(lo,hi);
    assert(v*w == value(a1,n)*w+y*w) by(nonlinear_arith) requires v == value(a1,n)+y;
    if subtract { assert(y*w == w*w-w-value(b1,n)*w) by(nonlinear_arith) requires y == w-1-value(b1,n); }
    units(w*w);
}

pub proof fn restored<const N: usize>(lo: [u64; N], hi: [u64; N], low: [u64; N], high: [u64; N], carry: bool,
    last: bool, negative: bool)
    requires negative ==> whole(lo,hi) > 0,
        ({ let (n,w) = (N as int,weight(N as int));
           let (x,y) = if negative { (w-1-value(lo,n),w-1-value(hi,n)) } else { (value(lo,n),value(hi,n)) };
           x+bit(negative) == value(low,n)+bit(carry)*w && y+bit(carry) == value(high,n)+bit(last)*w }),
    ensures whole(low,high) == if negative { weight(N as int)*weight(N as int)-whole(lo,hi) } else { whole(lo,hi) },
{
    let (n,w) = (N as int,weight(N as int));
    let (x,y) = if negative { (w-1-value(lo,n),w-1-value(hi,n)) } else { (value(lo,n),value(hi,n)) };
    halves_joined(x+bit(negative),y,value(low,n),value(high,n),bit(carry),bit(last),w);
    positive(lo,hi); positive(low,high);
    if negative { assert(y*w == w*w-w-value(hi,n)*w) by(nonlinear_arith) requires y == w-1-value(hi,n); }
    units(w*w);
}

/// A power below 2^(64 N) lies in the low half of its table entry.
pub proof fn short_power<const N: usize>(t: Seq<([u64; N], [u64; N])>, k: int)
    requires 0 < N, tens(t), 0 <= k < t.len(), pow(10,k as nat) < weight(N as int),
    ensures value(t[k].0,N as int) == pow(10,k as nat), N == 1 ==> k <= 19,
{
    assert(is_ten(t[k],k));
    bounded(t[k].0,N as int); bounded(t[k].1,N as int);
    high_part(value(t[k].0,N as int),value(t[k].1,N as int),weight(N as int));
    if N == 1 && k > 19 {
        reveal_with_fuel(weight,2);
        word_powers(); ten(19,20); power_order(20,k); assert(pow(10,19) == 10000000000000000000) by { reveal_with_fuel(pow,20); }
    }
}

/// Powers through P + 2 fit one half, with room for another bit.
proof fn power_fits<'a, const N: usize>(f: Limits<'a, N>, k: int)
    requires fits(f), 0 <= k <= f.p+2,
    ensures 2*pow(10,k as nat) <= weight(N as int),
{
    let wide = choose|wide: int| #[trigger] reaches(f,wide);
    assert(sound_near(f.cut[f.p+2],f.p+2,wide));
    power_order(k,f.p+2);
}

pub proof fn far_below(y: int, p: int, k: int)
    requires 0 <= y < pow(10,p as nat), 0 <= p < k,
    ensures jammed(y,pow(10,k as nat)) == if y != 0 { 1int } else { 0 },
{
    power_order(p,k);
    let d = pow(10,k as nat);
    assert(y/d == 0 && y%d == y) by(nonlinear_arith) requires 0 <= y < d;
}

pub(crate) proof fn near_cut<'a, const N: usize>(f: Limits<'a, N>, y: int, k: int)
    requires fits(f), 1 <= k <= f.p, 0 <= y < pow(10,f.p as nat),
    ensures exists|x: int| covers_near(f.cut[k],x,y), value((f.cut[k]).divisor,N as int) == pow(10,k as nat),
        y/pow(10,k as nat)+1 < weight(N as int), y/pow(10,k as nat) >= 0,
{
    let wide = choose|wide: int| #[trigger] reaches(f,wide);
    assert(sound_near(f.cut[k],k,wide));
    let (d,x) = (pow(10,k as nat),pow(10,wide as nat));
    lemma_pow_positive(10,k as nat);
    power_order(f.p as int,wide);
    assert(x <= d*x) by(nonlinear_arith) requires d >= 1, x >= 1;
    assert(covers_near(f.cut[k],x,y));
    power_fits(f,f.p as int);
    assert(0 <= y/d <= y) by(nonlinear_arith) requires y >= 0, d >= 1;
}

pub proof fn last_of_ten(q: int)
    ensures (q%10 == 0 || q%10 == 5) == (q%5 == 0),
{ }

/// The largest supported magnitude fits both halves.
pub(crate) proof fn table_room<'a, const N: usize>(f: Limits<'a, N>)
    requires valid(f),
    ensures pow(10,(f.p+f.cut.len()-1) as nat) < weight(N as int)*weight(N as int),
{
    let k = f.p+f.cut.len()-1;
    assert(is_ten(f.ten@[k],k));
    positive((f.ten[k]).0,(f.ten[k]).1);
}

/// A shifted coefficient and another one stay within the tables.
pub(crate) proof fn shift_fits<'a, const N: usize>(f: Limits<'a, N>, x: int, y: int, gap: int)
    requires 0 < N, fits(f), 0 <= x < pow(10,f.p as nat), 0 <= gap <= f.p+1,
    ensures pow(10,gap as nat) < weight(N as int), gap < f.ten.len(), 0 <= x*pow(10,gap as nat),
        y <= pow(10,f.p as nat) ==> x*pow(10,gap as nat)+y < pow(10,(f.p+f.cut.len()-1) as nat),
        N == 1 ==> x*pow(10,gap as nat) < HALF && (y <= pow(10,f.p as nat) ==> y < HALF),
{
    let p = f.p as int;
    let (one,g,h) = (pow(10,p as nat),pow(10,gap as nat),pow(10,(p+1) as nat));
    power_fits(f,gap); power_order(gap,p+1); power_order(p,p+1);
    joins(p,p+1); ten((2*p+1) as nat,(2*p+2) as nat); power_order(p,2*p+1);
    power_order(2*p+2,f.p+f.cut.len()-1);
    assert(0 <= x*g <= one*h) by(nonlinear_arith) requires 0 <= x < one, 1 <= g <= h;
    table_room(f);
    if N == 1 { reveal_with_fuel(weight,2); assert(weight(1)*weight(1) == 4*HALF) by(compute); }
}

/// A cut coefficient has fewer digits.
pub proof fn jam_small(y: int, p: int, t: int)
    requires 0 <= y < pow(10,p as nat), 1 <= p, 1 <= t,
    ensures 0 <= jammed(y,pow(10,t as nat)) <= pow(10,(p-1) as nat) < pow(10,p as nat),
{
    let (d,low) = (pow(10,t as nat),pow(10,(p-1) as nat));
    ten((p-1) as nat,p as nat); power_order(1,t); ten(0,1);
    lemma_fundamental_div_mod(y,d);
    let q = y/d;
    assert(0 <= q < low) by(nonlinear_arith) requires 0 <= y < 10*low, d >= 10, y == d*q+y%d, 0 <= y%d < d, low >= 1;
}

/// The cut operand stands for the exact one.
proof fn jam_stands(y: int, d: int)
    requires 0 <= y, 1 <= d,
    ensures stands(jammed(y,d),y,d),
{
    lemma_fundamental_div_mod(y,d);
    let (q,rem) = (y/d,y%d);
    assert(d*q == q*d && (q+1)*d == q*d+d) by(nonlinear_arith);
}

pub proof fn product_digits(a: int, b: int, p: int, most: int)
    requires 0 <= a < pow(10,p as nat), 0 <= b < pow(10,p as nat), 0 <= p, 2*p <= most,
    ensures a*b < pow(10,most as nat),
{
    let one = pow(10,p as nat);
    joins(p,p); power_order(2*p,most);
    assert(a*b < one*one) by(nonlinear_arith) requires 0 <= a < one, 0 <= b < one;
}

/// Multiples of five below a stand-in are below the exact value.
proof fn separated(m: int, v: int, t: int, c: int)
    requires stands(m,v,t), t >= 1, c%5 == 0,
    ensures c < m ==> c*t < v, c == m ==> c*t == v, c > m ==> c*t > v,
{
    if c < m { assert(c*t <= m*t-t) by(nonlinear_arith) requires c <= m-1, t >= 1; }
    if c > m { assert(c*t >= m*t+t) by(nonlinear_arith) requires c >= m+1, t >= 1; }
}

/// A stand-in rounds like the exact value.
proof fn same_rounding(neg: bool, m: int, v: int, k: int, t: int, r: Rounding)
    requires 1 <= k, 0 <= t, 0 <= m, 0 <= v, stands(m,v,pow(10,t as nat)),
    ensures rounded(neg,v,pow(10,(k+t) as nat),r) == rounded(neg,m,pow(10,k as nat),r),
        (v%pow(10,(k+t) as nat) == 0) == (m%pow(10,k as nat) == 0),
{
    let (u,d,h) = (pow(10,k as nat),pow(10,t as nat),5*pow(10,(k-1) as nat));
    joins(k,t); ten((k-1) as nat,k as nat);
    lemma_fundamental_div_mod(m,u);
    let (q,s) = (m/u,m%u);
    let (low,mid,high) = (q*u,q*u+h,q*u+u);
    assert(low%5 == 0 && mid%5 == 0 && high%5 == 0) by {
        let j = pow(10,(k-1) as nat);
        assert(low == 5*(2*(q*j)) && mid == 5*(2*(q*j)+j) && high == 5*(2*(q*j)+2*j)) by(nonlinear_arith)
            requires u == 10*j, h == 5*j, low == q*u, mid == q*u+h, high == q*u+u;
    }
    assert(u*q == low) by(nonlinear_arith) requires low == q*u;
    separated(m,v,d,low); separated(m,v,d,mid); separated(m,v,d,high);
    let big = u*d;
    let rest = v-q*big;
    assert(low*d == q*big && mid*d == q*big+h*d && high*d == q*big+big && 2*(h*d) == big) by(nonlinear_arith)
        requires low == q*u, mid == q*u+h, high == q*u+u, big == u*d, u == 2*h;
    assert(0 <= rest < big);
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(v,big,q,rest);
    assert(side(rest,big) == side(s,u));
}

/// Rounding a stand-in with more than P digits rounds the exact value.
pub(crate) proof fn transferred<'a, const N: usize>(f: Limits<'a, N>, neg: bool, m: int, v: int, exp: int, t: int,
    r: Rounding, z: Option<Rounded<N>>)
    requires valid(f), 0 <= t, pow(10,f.p as nat) <= m, pow(10,f.p as nat) <= v, stands(m,v,pow(10,t as nat)),
        outcome(f,neg,m,exp+t,r,z),
    ensures outcome(f,neg,v,exp,r,z),
{
    let k = choose|k: int| #[trigger] long(f,neg,m,exp+t,r,k,z);
    let (p,d) = (f.p as int,pow(10,t as nat));
    lemma_pow_positive(10,p as nat); lemma_pow_positive(10,t as nat);
    same_rounding(neg,m,v,k,t,r);
    let (low,high) = (pow(10,(p+k-1) as nat),pow(10,(p+k) as nat));
    ten((p+k-2) as nat,(p+k-1) as nat); ten((p+k-1) as nat,(p+k) as nat);
    separated(m,v,d,low); separated(m,v,d,high);
    joins(p+k-1,t); joins(p+k,t);
    assert(p+(k+t)-1 == p+k-1+t && p+(k+t) == p+k+t);
    assert(long(f,neg,v,exp,r,k+t,z));
}

/// A multiple of five can be added on both sides.
proof fn stands_with(a: int, j: int, y: int, d: int, minus: bool)
    requires stands(j,y,d), a%5 == 0,
    ensures stands(a+signed(minus,j),a*d+signed(minus,y),d),
{
    if minus { assert((a-j)*d == a*d-j*d) by(nonlinear_arith); }
    else { assert((a+j)*d == a*d+j*d) by(nonlinear_arith); }
}

/// Products with powers of ten from the P + 1st.
proof fn raised(p: int, x: int, t: int)
    requires 1 <= p, 1 <= x, 1 <= t,
    ensures ({ let (g,all) = (pow(10,(p+1) as nat),pow(10,(p+1+t) as nat));
        x*all == (x*g)*pow(10,t as nat) && (x*g)%5 == 0 && x*g >= 10*pow(10,p as nat) && x*all >= 10*pow(10,p as nat) }),
{
    let (one,d,g,all) = (pow(10,p as nat),pow(10,t as nat),pow(10,(p+1) as nat),pow(10,(p+1+t) as nat));
    joins(p+1,t); ten(p as nat,(p+1) as nat); power_order(p+1,p+1+t);
    assert(x*all == (x*g)*d) by(nonlinear_arith) requires all == g*d;
    assert(x*g == 5*(2*(x*one))) by(nonlinear_arith) requires g == 10*one;
    assert(x*g >= g && x*all >= all) by(nonlinear_arith) requires x >= 1, g >= 1, all >= 1;
}

/// The aligned sum with a cut operand, for x ≥ 1 and a gap above P + 1.
proof fn dominant(p: int, x: int, y: int, minus: bool, gap: int)
    requires 1 <= p, 1 <= x, 0 <= y < pow(10,p as nat), p+1 < gap,
    ensures ({ let (d,g) = (pow(10,(gap-p-1) as nat),pow(10,(p+1) as nat));
        let (m,v) = (x*g+signed(minus,jammed(y,d)),x*pow(10,gap as nat)+signed(minus,y));
        stands(m,v,d) && m >= pow(10,p as nat) && v >= pow(10,p as nat) }),
{
    let t = gap-p-1;
    let d = pow(10,t as nat);
    lemma_pow_positive(10,t as nat);
    raised(p,x,t); jam_small(y,p,t); jam_stands(y,d);
    stands_with(x*pow(10,(p+1) as nat),jammed(y,d),y,d,minus);
}

/// The rounded aligned sum is the rounded exact sum.
pub(crate) proof fn summed<'a, const N: usize>(f: Limits<'a, N>, neg: bool, x: int, ex: int, minus: bool, y: int,
    ey: int, exp: int, r: Rounding, z: (bool, Option<Rounded<N>>))
    requires fits(f), ey <= ex, 0 <= x, 0 <= y < pow(10,f.p as nat),
        ({ let (gap,most) = (ex-ey,f.p+1);
           let far = gap > most && x != 0;
           let shift = pow(10,(if gap > most { most as int } else { gap }) as nat);
           exp == (if far { ex-most } else { ey })
           && settles(f,neg,minus,signed(neg,x*shift)+signed(minus,if far { jammed(y,pow(10,(gap-most) as nat)) } else { y }),
               exp,r,z) }),
    ensures settles(f,neg,minus,total(neg,x,ex,minus,y,ey),ey,r,z),
        settles(f,minus,neg,total(minus,y,ey,neg,x,ex),ey,r,z),
{
    let (p,gap) = (f.p as int,ex-ey);
    let all = pow(10,gap as nat);
    ten(0,1);
    assert(signed(neg,x)*all == signed(neg,x*all)) by(nonlinear_arith)
        requires signed(neg,x) == if neg { -x } else { x }, signed(neg,x*all) == if neg { -(x*all) } else { x*all };
    let near = signed(neg,x)*all+signed(minus,y);
    assert(total(neg,x,ex,minus,y,ey) == near && total(minus,y,ey,neg,x,ex) == near) by {
        assert(signed(minus,y)*1 == signed(minus,y)) by(nonlinear_arith);
    }
    if gap > p+1 && x != 0 {
        dominant(p,x,y,neg != minus,gap);
        let d = pow(10,(gap-p-1) as nat);
        let (m,v) = (x*pow(10,(p+1) as nat)+signed(neg != minus,jammed(y,d)),x*all+signed(neg != minus,y));
        lemma_pow_positive(10,p as nat);
        assert(near == signed(neg,v));
        transferred(f,z.0,m,v,ey,gap-p-1,r,z.1);
    } else if gap > p+1 {
        units(all); units(pow(10,(p+1) as nat));
        assert(near == signed(minus,y));
    }
}
}
