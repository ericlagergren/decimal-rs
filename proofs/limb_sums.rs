//! Proofs for exact sums of scaled limbs and the quotient of two of them.
use vstd::{
    arithmetic::{
        div_mod::{lemma_div_is_ordered, lemma_fundamental_div_mod, lemma_fundamental_div_mod_converse},
        power::{lemma_pow_adds, lemma_pow_increases, lemma_pow_positive, lemma_pow0, lemma_pow1, pow},
        power2::{lemma_pow2_adds, lemma_pow2_pos, lemma_pow2_strictly_increases, lemma2_to64},
    },
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecBitOr, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecNeg, SpecOrd,
        Seq, SpecShl, SpecShr, SpecSub, int, nat, sub, verus,
    },
    std_specs::bits::u64_leading_zeros,
};

use crate::{
    limb_loops::{above, fused, halves_of_base, leading_bit, leading_word, normalized, short, top_limb, two, weight_two, weights},
    limb_steps::{base, bounded, positive, value, weight, zeros},
    sums::Total,
};

verus! {
// The verifier's library does not specify this.
pub assume_specification [u64::pow] (x: u64, n: u32) -> (z: u64)
    requires x == 10, n <= 19,
    ensures z == pow(10,n as nat);

/// Exponents stay far enough from the ends of i64 to subtract them.
pub open spec const FAR: int = 2305843009213693952;

pub open spec fn growth(n: int) -> int { n*10/3+1 }

/// A sum as an integer in units of 10^f.
pub(crate) open spec fn amount<const L: usize>(t: Total<L>, s: int, f: int) -> int {
    value(t.sums[s],L as int)*pow(10,(t.e-f) as nat)
}

/// The sums hold at most this many terms, each below 2^top.
pub(crate) open spec fn roomy<const L: usize>(t: Total<L>, count: int) -> bool {
    1 <= L <= 1024 && 0 <= count <= base() && t.top <= 64*(L-1)
    && (t.e == i64::MAX || -FAR <= t.e <= FAR)
    && forall|s: int| 0 <= s < 2 ==> value(#[trigger] t.sums[s],L as int)+count <= count*two(t.top as int)
        && (t.e == i64::MAX ==> value(t.sums[s],L as int) == 0)
}

/// The quotient of n and d in units of 10^-k.
pub open spec fn quotient_of(n: int, d: int, k: int, q: int, tail: bool) -> bool {
    let (a,b) = if k >= 0 { (n*pow(10,k as nat),d) } else { (n,d*pow(10,(-k) as nat)) };
    q == a/b && tail == (a%b != 0)
}

pub proof fn one_power()
    ensures pow(10,0) == 1, two(0) == 1, weight(0) == 1,
{ lemma_pow0(10); lemma2_to64(); }

pub proof fn unscaled(v: int, gap: nat)
    requires gap == 0,
    ensures v*pow(10,gap) == v,
{ one_power(); assert(v*1 == v); }

/// 2^n grows with n.
pub proof fn grows(n: int, m: int)
    requires 0 <= n <= m,
    ensures 1 <= two(n) <= two(m),
{ lemma_pow2_pos(n as nat); if n < m { lemma_pow2_strictly_increases(n as nat,m as nat); } }

pub proof fn lighter(n: int, m: int)
    requires 0 <= n <= m,
    ensures 1 <= weight(n) <= weight(m), n < m ==> weight(n) < weight(m),
{
    weight_two(n); weight_two(m); grows(64*n,64*m);
    if n < m { lemma_pow2_strictly_increases((64*n) as nat,(64*m) as nat); }
}

/// Adding exponents multiplies both kinds of powers.
pub proof fn joins(n: int, m: int)
    requires 0 <= n, 0 <= m,
    ensures pow(10,(n+m) as nat) == pow(10,n as nat)*pow(10,m as nat), two(n+m) == two(n)*two(m),
        pow(10,n as nat) >= 1, pow(10,m as nat) >= 1, two(n) >= 1, two(m) >= 1,
{
    lemma_pow_adds(10,n as nat,m as nat); lemma_pow2_adds(n as nat,m as nat);
    lemma_pow_positive(10,n as nat); lemma_pow_positive(10,m as nat);
    lemma_pow2_pos(n as nat); lemma_pow2_pos(m as nat);
}

/// Products of ordered nonnegative factors are ordered.
proof fn larger(a: int, b: int, c: int, d: int)
    requires 0 <= a <= b, 0 <= c <= d,
    ensures 0 <= a*c <= b*d,
{ assert(0 <= a*c <= b*d) by(nonlinear_arith) requires 0 <= a <= b, 0 <= c <= d; }

/// Three digits need less than ten bits.
pub proof fn ten_fits(n: int)
    requires 0 <= n,
    ensures pow(10,n as nat) <= two(growth(n)), pow(10,n as nat) >= 1,
    decreases n,
{
    lemma_pow_positive(10,n as nat);
    if n < 3 {
        reveal_with_fuel(pow,3); lemma2_to64();
        assert(growth(0) == 1 && growth(1) == 4 && growth(2) == 7);
    } else {
        ten_fits(n-3);
        joins(n-3,3); joins(growth(n-3),10);
        lemma2_to64(); reveal_with_fuel(pow,4);
        assert(growth(n) == growth(n-3)+10);
        larger(pow(10,(n-3) as nat),two(growth(n-3)),pow(10,3),two(10));
    }
}

/// One pass of a factor of 10^k over the first n limbs.
pub proof fn scaled_once<const N: usize>(first: [u64; N], a: [u64; N], n: int, carry: int, ten: int,
    k: nat, places: nat, total: int)
    requires 0 <= n <= N, 1 <= k <= places, ten == pow(10,k), 0 <= carry < base(),
        value(a,n)+carry*weight(n) == value(first,n)*ten, value(first,N as int)*pow(10,places) == total,
        total < weight(N as int), forall|i: int| n <= i < N ==> first[i] == 0,
        forall|i: int| n <= i < N ==> a[i] == first[i], n > 0 ==> first[n-1] != 0,
    ensures (value(a,n)+carry*weight(n))*pow(10,(places-k) as nat) == total, value(a,N as int) == value(a,n),
        carry != 0 ==> n < N, carry == 0 && n > 0 ==> a[n-1] != 0,
{
    let (v,x) = (value(first,n),(places-k) as int);
    zeros(first,n,N as int); zeros(a,n,N as int);
    joins(k as int,x);
    let (t,w) = (pow(10,x as nat),weight(n));
    assert((v*ten)*t == v*(ten*t)) by(nonlinear_arith);
    bounded(first,n); bounded(a,n);
    if carry != 0 && n == N {
        assert(v*ten >= w) by(nonlinear_arith) requires v*ten == value(a,n)+carry*w, carry >= 1, value(a,n) >= 0, w >= 1;
        assert((v*ten)*t >= w) by(nonlinear_arith) requires v*ten >= w, t >= 1, w >= 1;
    }
    if carry == 0 && n > 0 {
        tight(first,n);
        assert(v*ten >= v) by(nonlinear_arith) requires v >= 0, ten >= 1;
        bounded(a,n-1);
        assert(0*w == 0);
        if a[n-1] == 0 { assert(a[n-1]*weight(n-1) == 0) by(nonlinear_arith) requires a[n-1] == 0; }
    }
}

/// The top limb bounds a value from below.
pub proof fn tight<const N: usize>(a: [u64; N], n: int)
    requires 0 < n <= N, a[n-1] != 0,
    ensures value(a,n) >= weight(n-1), value(a,n) >= a[n-1]*weight(n-1),
{
    bounded(a,n-1);
    let (x,w) = (a[n-1] as int,weight(n-1));
    assert(x*w >= w) by(nonlinear_arith) requires x >= 1, w >= 1;
}

pub(crate) proof fn nothing<const L: usize>(t: Total<L>, s: int, f: int)
    requires value(t.sums[s],L as int) == 0,
    ensures amount(t,s,f) == 0,
{ let p = pow(10,(t.e-f) as nat); assert(0*p == 0) by(nonlinear_arith); }

/// Adding zero leaves room and every amount.
pub(crate) proof fn unchanged<const L: usize>(t: Total<L>, v: int, e: int)
    requires v == 0,
    ensures forall|c: int| 0 <= c < base() && #[trigger] roomy(t,c) ==> roomy(t,c+1),
        forall|f: int| v*#[trigger] pow(10,(e-f) as nat) == 0,
{
    assert forall|c: int| 0 <= c < base() && #[trigger] roomy(t,c) implies roomy(t,c+1) by {
        let p = two(t.top as int);
        grows(t.top as int,t.top as int);
        assert((c+1)*p == c*p+p) by(nonlinear_arith);
    }
    assert forall|f: int| v*#[trigger] pow(10,(e-f) as nat) == 0 by {
        let p = pow(10,(e-f) as nat);
        assert(v*p == 0) by(nonlinear_arith) requires v == 0;
    }
}

/// The bit counts of an aligned term.
pub proof fn term_bits(m: [u64; 8], n: int, gap: int)
    requires 0 < n <= 8, m[n-1] != 0, forall|i: int| n <= i < 8 ==> m[i] == 0, 0 <= gap,
    ensures ({ let lz = u64_leading_zeros(m[n-1]); let g = if gap == 0 { 0 } else { growth(gap) };
        let x = value(m,8)*pow(10,gap as nat);
        0 <= lz < 64 && 0 < x < two(64*n+g-lz) && two(64*n+g-lz) <= two(64*n+g) }),
{
    let lz = u64_leading_zeros(m[n-1]); let g = if gap == 0 { 0 } else { growth(gap) };
    leading_bit(m,n-1);
    let b = 64*n-lz;
    ten_fits(gap); one_power();
    joins(b,g);
    grows(b+g,64*n+g);
    let (v,t) = (value(m,8),pow(10,gap as nat));
    assert(0 < v*t < two(b)*two(g)) by(nonlinear_arith) requires 0 < v < two(b), 1 <= t <= two(g);
}

pub proof fn term_fits(x: int, top: int, l: int)
    requires 1 <= l, 0 <= top <= 64*(l-1), x < two(top),
    ensures x < weight(l-1), x < weight(l),
{ weight_two(l-1); grows(top,64*(l-1)); lighter(l-1,l); }

/// One more term below 2^top still leaves the last limb room.
pub(crate) proof fn room_for<const L: usize>(t: Total<L>, c: int, side: int, x: int, top: int)
    requires roomy(t,c), c < base(), 0 <= side < 2, 0 <= x < two(top), t.top <= top <= 64*(L-1),
    ensures forall|s: int| 0 <= s < 2 ==> value(#[trigger] t.sums[s],L as int)+(if s == side { x } else { 0 })+(c+1) <= (c+1)*two(top),
        value(t.sums[side],L as int)+x < weight(L as int),
{
    let (p,q) = (two(t.top as int),two(top));
    grows(t.top as int,top);
    assert(c*p <= c*q) by(nonlinear_arith) requires p <= q, 0 <= c;
    assert((c+1)*q == c*q+q) by(nonlinear_arith);
    weight_two(L-1); grows(top,64*(L-1));
    let w = weight(L-1);
    assert((c+1)*q <= w*base()) by(nonlinear_arith) requires 0 <= c+1 <= base(), 0 <= q <= w;
    assert(value(t.sums[side],L as int)+c <= c*p);
}

/// The aligned term fits its sum.
pub(crate) proof fn accepts<const L: usize>(t: Total<L>, c: int, side: int, m: [u64; 8], n: int, gap: int, x: int,
    top: int, high: int)
    requires roomy(t,c), c < base(), 0 <= side < 2, 0 <= gap, x == value(m,8)*pow(10,gap as nat), 0 < x < two(top),
        0 <= top, high == if top > t.top { top } else { t.top as int }, top <= 64*(L-1), 0 <= n <= 8,
        forall|i: int| n <= i < 8 ==> m[i] == 0,
    ensures value(t.sums[side],L as int)+x < weight(L as int), value(m,n) == value(m,8),
        gap == 0 ==> x == value(m,n), x < two(high),
{
    grows(top,high);
    room_for(t,c,side,x,high);
    zeros(m,n,8);
    if gap == 0 { unscaled(value(m,8),gap as nat); }
}

/// What the total holds after adding a term to one side.
pub(crate) proof fn accepted<const L: usize>(first: Total<L>, t: Total<L>, z: Total<L>, side: int, m: int, e: int, x: int)
    requires 0 <= side < 2, t.e <= e, x == m*pow(10,(e-t.e) as nat), 0 <= x < two(z.top as int),
        z.e == t.e, t.top <= z.top <= 64*(L-1), t.e != i64::MAX,
        value(z.sums[side],L as int) == value(t.sums[side],L as int)+x, z.sums[1-side] == t.sums[1-side],
        forall|c: int| 0 <= c < base() && #[trigger] roomy(first,c) ==> roomy(t,c),
        forall|s: int, f: int| 0 <= s < 2 && f <= t.e ==> #[trigger] amount(t,s,f) == amount(first,s,f),
    ensures forall|c: int| 0 <= c < base() && #[trigger] roomy(first,c) ==> roomy(z,c+1),
        forall|s: int, f: int| 0 <= s < 2 && f <= z.e ==> #[trigger] amount(z,s,f)
            == amount(first,s,f)+(if s == side { m*pow(10,(e-f) as nat) } else { 0 }),
{
    assert forall|c: int| 0 <= c < base() && #[trigger] roomy(first,c) implies roomy(z,c+1) by {
        assert(roomy(t,c));
        room_for(t,c,side,x,z.top as int);
        assert forall|s: int| 0 <= s < 2 implies value(#[trigger] z.sums[s],L as int)+(c+1) <= (c+1)*two(z.top as int) by {
            assert(value(t.sums[s],L as int)+(if s == side { x } else { 0 })+(c+1) <= (c+1)*two(z.top as int));
            assert(s == side || s == 1-side);
        }
    }
    assert forall|s: int, f: int| 0 <= s < 2 && f <= z.e implies #[trigger] amount(z,s,f)
        == amount(first,s,f)+(if s == side { m*pow(10,(e-f) as nat) } else { 0 }) by {
        assert(amount(t,s,f) == amount(first,s,f));
        assert(s == side || s == 1-side);
        finer(value(t.sums[s],L as int),m,e-t.e,t.e-f);
    }
}

/// Scaling every term by 10^gap keeps the bound.
pub(crate) proof fn room_to_scale<const L: usize>(t: Total<L>, c: int, s: int, gap: int)
    requires roomy(t,c), 0 <= s < 2, 0 <= gap, t.top+growth(gap) <= 64*(L-1),
    ensures value(t.sums[s],L as int)*pow(10,gap as nat)+c <= c*two(t.top+growth(gap)),
        value(t.sums[s],L as int)*pow(10,gap as nat) < weight(L as int),
{
    let g = growth(gap); let top = t.top as int;
    ten_fits(gap); joins(top,g); bounded(t.sums[s],L as int);
    let (v,k,p,q) = (value(t.sums[s],L as int),pow(10,gap as nat),two(top),two(g));
    assert(v <= c*(p-1)) by(nonlinear_arith) requires v+c <= c*p;
    larger(v,c*(p-1),k,q);
    assert((c*(p-1))*q == c*(p*q)-c*q) by(nonlinear_arith);
    assert(c*q >= c) by(nonlinear_arith) requires c >= 0, q >= 1;
    weight_two(L-1); grows(top+g,64*(L-1));
    let (w,z) = (weight(L-1),two(top+g));
    assert(c*z <= w*base()) by(nonlinear_arith) requires 0 <= c <= base(), 0 <= z <= w;
    lighter(0,L as int);
    if c == 0 {
        assert(c*p == 0) by(nonlinear_arith) requires c == 0;
        assert(v*k == 0) by(nonlinear_arith) requires v == 0;
    }
}

/// Sums at a coarser unit agree at every finer one.
pub proof fn finer(v: int, m: int, gap: int, d: int)
    requires 0 <= gap, 0 <= d,
    ensures (v+m*pow(10,gap as nat))*pow(10,d as nat) == v*pow(10,d as nat)+m*pow(10,(gap+d) as nat),
{
    joins(gap,d);
    let (p,q) = (pow(10,gap as nat),pow(10,d as nat));
    assert((v+m*p)*q == v*q+m*(p*q)) by(nonlinear_arith);
}

/// The same leading limbs in arrays of different lengths.
pub proof fn copied<const N: usize, const M: usize>(a: [u64; N], c: [u64; M], n: int)
    requires 0 <= n <= N, n <= M, forall|i: int| 0 <= i < n ==> a[i] == c[i],
        forall|i: int| n <= i < N ==> a[i] == 0, forall|i: int| n <= i < M ==> c[i] == 0,
    ensures value(a,N as int) == value(c,M as int),
{ shared(a,c,n); zeros(a,n,N as int); zeros(c,n,M as int); }

pub proof fn shared<const N: usize, const M: usize>(a: [u64; N], c: [u64; M], n: int)
    requires 0 <= n <= N, n <= M, forall|i: int| 0 <= i < n ==> a[i] == c[i],
    ensures value(a,n) == value(c,n),
    decreases n,
{ if n > 0 { shared(a,c,n-1); } }

/// The highest differing limb decides a comparison.
pub proof fn decided<const N: usize>(a: [u64; N], b: [u64; N], i: int, n: int)
    requires 0 <= i < n <= N, a[i] != b[i], forall|j: int| i < j < n ==> a[j] == b[j],
    ensures (a[i] < b[i]) == (value(a,n) < value(b,n)),
    decreases n,
{
    if n > i+1 { decided(a,b,i,n-1); } else {
        bounded(a,i); bounded(b,i);
        let (x,y,w) = (a[i] as int,b[i] as int,weight(i));
        if x < y { assert(x*w+w <= y*w) by(nonlinear_arith) requires x+1 <= y, w >= 1; }
        else { assert(y*w+w <= x*w) by(nonlinear_arith) requires y+1 <= x, w >= 1; }
    }
}

/// One column of an addition in place.
pub proof fn carried_on(old: int, x: int, t: int, from: int, to: int, w: int)
    requires old+x+from == t+to*base(),
    ensures (t-old)*w+to*(w*base()) == x*w+from*w,
{
    assert((t-old)*w+to*(w*base()) == (t-old+to*base())*w) by(nonlinear_arith);
    assert((x+from)*w == x*w+from*w) by(nonlinear_arith);
    assert(t-old+to*base() == x+from);
}

/// A left shift that keeps the carried bits in a word of their own.
pub proof fn fused_low(x: u64, below: u64, s: u32)
    requires 0 < s < 64,
    ensures below >> ((64-s) as u32) == above(below as int,s as int),
        (x << s | below >> ((64-s) as u32))+above(x as int,s as int)*base() == x*two(s as int)+above(below as int,s as int),
        x >> ((64-s) as u32) == above(x as int,s as int),
{ word_above(x,s); word_above(below,s); let (t,u) = ((64-s) as u32,(63-s) as u32);
    assert(below >> t == (below >> 1) >> u) by(bit_vector) requires 0 < s < 64, t == sub(64,s), u == sub(63,s);
    fused(x,below,s); }

proof fn word_above(x: u64, s: u32)
    requires 0 < s < 64,
    ensures x >> ((64-s) as u32) == above(x as int,s as int),
{
    let (t,u) = ((64-s) as u32,(63-s) as u32);
    assert(x >> t == (0u64 << s) | ((x >> 1) >> u)) by(bit_vector) requires 0 < s < 64, t == sub(64,s), u == sub(63,s);
    fused(0,x,s);
    nothing_above(s as int);
}

pub proof fn nothing_above(s: int)
    ensures above(0,s) == 0,
{ assert(0*two(s) == 0) by(nonlinear_arith); }

pub proof fn stacked(v: int, x: int, w: int, m: int)
    ensures (v+x*w)*m == v*m+x*(m*w),
{ assert((v+x*w)*m == v*m+x*(m*w)) by(nonlinear_arith); }

/// A shorter dividend is its own remainder.
pub proof fn shorter<const N: usize>(a: [u64; N], p: int, b: [u64; N], q: int)
    requires 0 <= p < q <= N, b[q-1] != 0, forall|i: int| p <= i < N ==> a[i] == 0,
        forall|i: int| q <= i < N ==> b[i] == 0, value(a,N as int) > 0,
    ensures value(a,N as int)/value(b,N as int) == 0, value(a,N as int)%value(b,N as int) != 0,
{
    zeros(a,p,N as int); zeros(b,q,N as int); bounded(a,p); tight(b,q); lighter(p,q-1);
    lemma_fundamental_div_mod_converse(value(a,N as int),value(b,N as int),0,value(a,N as int));
}

/// The shifted divisor fills its last limb and no more.
pub proof fn full<const N: usize>(b: [u64; N], z: [u64; N], q: int, s: int)
    requires 0 < q <= N, b[q-1] != 0, s == u64_leading_zeros(b[q-1]), forall|i: int| q <= i < N ==> b[i] == 0,
        value(z,N as int) == value(b,N as int)*two(s),
    ensures z[q-1] >= 9223372036854775808, forall|i: int| q <= i < N ==> z[i] == 0, value(b,N as int) > 0,
        value(z,q) == value(z,N as int),
{
    let x = b[q-1] as int; let (v,w,p) = (value(b,q-1),weight(q-1),two(s));
    leading_word(b[q-1]); normalized(x,64-s,s); halves_of_base(64); halves_of_base(63); halves_of_base(s);
    zeros(b,q,N as int); bounded(b,q-1); tight(b,q);
    let n = 64-s;
    joins(n,s);
    assert((x+1)*p <= base()) by(nonlinear_arith) requires x+1 <= two(n), two(n)*p == base(), p >= 1;
    assert((v+x*w)*p < base()*w) by(nonlinear_arith) requires 0 <= v < w, (x+1)*p <= base(), p >= 1, x >= 0;
    assert(2*((v+x*w)*p) >= base()*w) by(nonlinear_arith) requires 0 <= v, 2*(x*p) >= base(), p >= 1, w >= 1;
    assert(base()*w == w*base()) by(nonlinear_arith);
    short(z,q,N as int);
    top_limb(z,q);
}

/// The leading q limbs of the shifted dividend are below the divisor.
pub proof fn leading_part<const N: usize>(n: int, rem: int, rest: int, b: [u64; N], p: int, q: int, s: int)
    requires 0 < q <= p < N, 0 <= n < weight(p), 0 <= rest, n*two(s) == rest+rem*weight(p-q+1), b[q-1] != 0, 0 <= s < 64,
    ensures rem < value(b,q)*two(s),
{
    let (j,w,m,t) = (p-q+1,weight(p-q+1),weight(q-1),two(s));
    halves_of_base(s); positive(j); positive(q-1); weights(q-1,j); tight(b,q);
    assert(rem*w < (m*t)*w) by(nonlinear_arith) requires rem*w <= n*t, n < m*w, t >= 1;
    assert(rem < m*t) by(nonlinear_arith) requires rem*w < (m*t)*w, w >= 1;
    assert(m*t <= value(b,q)*t) by(nonlinear_arith) requires m <= value(b,q), t >= 1;
}

/// There is a remainder exactly if a limb of it is nonzero.
pub proof fn whole_remainder<const N: usize>(rem: [u64; N], q: int, r: int, p: int, tail: bool)
    requires 0 <= q <= N, value(rem,q) == r*p, p >= 1, 0 <= r,
        tail == exists|i: int| 0 <= i < N && rem[i] != 0, forall|i: int| q <= i < N ==> rem[i] == 0,
    ensures tail == (r != 0),
{
    if tail {
        let i = choose|i: int| 0 <= i < N && rem[i] != 0;
        nonzero(rem,i,q);
        if r == 0 { assert(r*p == 0) by(nonlinear_arith) requires r == 0; }
    } else {
        zeros(rem,0,q);
        assert(r == 0) by(nonlinear_arith) requires r*p == 0, p >= 1;
    }
}

pub proof fn nonzero<const N: usize>(a: [u64; N], i: int, n: int)
    requires 0 <= i < n <= N, a[i] != 0,
    ensures value(a,n) > 0,
    decreases n,
{
    if n == i+1 { tight(a,n); positive(i); } else {
        nonzero(a,i,n-1); positive(n-1);
        let (x,w) = (a[n-1] as int,weight(n-1));
        assert(x*w >= 0) by(nonlinear_arith) requires x >= 0, w >= 1;
    }
}

pub proof fn enough(a: int, b: int, t: int)
    requires t*b <= a, b > 0, t >= 0,
    ensures a/b >= t,
{
    lemma_fundamental_div_mod(a,b);
    let (q,r) = (a/b,a%b);
    assert(q >= t) by(nonlinear_arith) requires t*b <= b*q+r, r < b, b > 0;
}

spec fn low_bound(k: nat) -> bool decreases k {
    two(93*k as int/28) <= pow(10,k) && (k == 0 || low_bound((k-1) as nat))
}
spec fn high_bound(k: nat) -> bool decreases k {
    pow(10,k) <= two(196*k as int/59+1) && (k == 0 || high_bound((k-1) as nat))
}
proof fn low_from(n: nat, k: nat)
    requires low_bound(n), k <= n, ensures low_bound(k), decreases n,
{ if k < n { low_from((n-1) as nat,k); } }
proof fn high_from(n: nat, k: nat)
    requires high_bound(n), k <= n, ensures high_bound(k), decreases n,
{ if k < n { high_from((n-1) as nat,k); } }

/// 93 / 28 is just below the binary logarithm of ten.
proof fn ten_above(k: nat)
    ensures two(93*k as int/28) <= pow(10,k),
    decreases k,
{
    assert(low_bound(28)) by(compute_only);
    if k < 28 { low_from(28,k); } else {
        ten_above((k-28) as nat); low_from(28,28);
        joins(k-28,28); joins(93*(k-28)/28,93);
        larger(two(93*(k-28)/28),pow(10,(k-28) as nat),two(93),pow(10,28));
        assert(93*k as int/28 == 93*(k-28)/28+93);
    }
}

/// 196 / 59 is just above it.
proof fn ten_below(k: nat)
    ensures pow(10,k) <= two(196*k as int/59+1),
    decreases k,
{
    assert(high_bound(58)) by(compute_only);
    if k < 59 { high_from(58,k); } else {
        ten_below((k-59) as nat);
        assert(pow(10,59) <= two(196)) by(compute_only);
        joins(k-59,59); joins(196*(k-59)/59+1,196);
        larger(pow(10,(k-59) as nat),two(196*(k-59)/59+1),pow(10,59),two(196));
        assert(196*k as int/59+1 == 196*(k-59)/59+1+196);
    }
}

/// The scale brings the quotient close to 280 bits for any operands.
pub proof fn quotient_range(n: int, d: int, x: int, y: int, k: int)
    requires 1 <= x <= 1024, 1 <= y <= 1024, two(x-1) <= n < two(x), two(y-1) <= d < two(y),
        280+y-x >= 0 ==> k == (280+y-x)*1233/4096, 280+y-x < 0 ==> k == -((x-y-280)*1233/4096),
    ensures -400 <= k <= 400, pow(10,80) >= 1, ({
        let (a,b) = if k >= 0 { (n*pow(10,k as nat),d) } else { (n,d*pow(10,(-k) as nat)) };
        0 < a < weight(22) && 0 < b < weight(22) && pow(10,80)*b <= a && a < two(290)*b }),
{
    let t = if k >= 0 { k } else { -k };
    ten_above(t as nat); ten_below(t as nat); ten_below(80);
    let (l,h,p) = (93*t/28,196*t/59+1,pow(10,t as nat));
    weight_two(22);
    grows(0,x-1); grows(0,y-1); grows(0,266); grows(0,290);
    assert(196*80int/59+1 == 266);
    let z = pow(10,80);
    lemma_pow_positive(10,80); lemma_pow_positive(10,t as nat);
    if k >= 0 {
        joins(x-1,l); joins(x,h); joins(266,y); joins(290,y-1);
        grows(266+y,x-1+l); grows(x+h,290+y-1); grows(x+h,1408); grows(y,1408);
        larger(two(x-1),n,two(l),p);
        assert(n*p < two(x)*two(h)) by(nonlinear_arith) requires 0 < n < two(x), 1 <= p <= two(h);
        larger(z,two(266),d,two(y));
        larger(two(290),two(290),two(y-1),d);
        larger(1,n,1,p);
    } else {
        joins(y,h); joins(y-1,l); joins(266,y+h); joins(290,y-1+l);
        grows(266+y+h,x-1); grows(x,290+y-1+l); grows(y+h,1408); grows(x,1408);
        assert(d*p < two(y)*two(h)) by(nonlinear_arith) requires 0 < d < two(y), 1 <= p <= two(h);
        larger(z,two(266),d*p,two(y+h));
        larger(two(y-1),d,two(l),p);
        larger(two(290),two(290),two(y-1+l),d*p);
        larger(1,d,1,p);
        assert(0 < n);
    }
}

/// The lengths that the quotient range allows.
pub proof fn limb_counts<const N: usize>(a: [u64; N], p: int, b: [u64; N], q: int)
    requires 0 <= p <= N, 0 <= q <= N, N == 24, p > 0 ==> a[p-1] != 0, q > 0 ==> b[q-1] != 0,
        forall|i: int| p <= i < N ==> a[i] == 0, forall|i: int| q <= i < N ==> b[i] == 0,
        0 < value(a,24) < weight(22), 0 < value(b,24) < weight(22), value(a,24) < two(290)*value(b,24),
    ensures 0 < p < 24, 0 < q < 24, p < q+8,
{
    zeros(a,p,24); zeros(b,q,24); bounded(b,q);
    if p > 0 { tight(a,p); if p >= 24 { lighter(22,p-1); } }
    if q > 0 { tight(b,q); if q >= 24 { lighter(22,q-1); } }
    if p >= q+8 {
        weight_two(5); grows(290,320); weights(q,5); lighter(q+5,p-1);
        larger(two(290),weight(5),value(b,24),weight(q));
        assert(weight(5)*weight(q) == weight(q)*weight(5)) by(nonlinear_arith);
    }
}

/// The low n limbs of a slice.
pub open spec fn number(s: Seq<u64>, n: int) -> int decreases n {
    if n <= 0 { 0 } else { number(s,n-1)+s[n-1]*weight(n-1) }
}

/// A slice without a nonzero limb is zero.
pub proof fn none(s: Seq<u64>, n: int)
    requires 0 <= n <= s.len(), forall|i: int| n <= i < s.len() ==> s[i] == 0,
    ensures number(s,s.len() as int) == number(s,n), n == 0 ==> number(s,s.len() as int) == 0,
{ tail_of(s,n,s.len() as int); }

proof fn tail_of(s: Seq<u64>, n: int, m: int)
    requires 0 <= n <= m <= s.len(), forall|i: int| n <= i < s.len() ==> s[i] == 0,
    ensures number(s,m) == number(s,n),
    decreases m-n,
{ if m > n { tail_of(s,n,m-1); assert(0*weight(m-1) == 0); } }

/// An array with the limbs of a slice, padded with zeros.
pub proof fn sliced<const N: usize>(s: Seq<u64>, a: [u64; N], n: int)
    requires 0 <= n <= s.len(), n <= N, forall|i: int| 0 <= i < n ==> a[i] == s[i],
        forall|i: int| n <= i < s.len() ==> s[i] == 0, forall|i: int| n <= i < N ==> a[i] == 0,
    ensures value(a,N as int) == number(s,s.len() as int),
{ tail_of(s,n,s.len() as int); zeros(a,n,N as int); sliced_low(s,a,n); }

proof fn sliced_low<const N: usize>(s: Seq<u64>, a: [u64; N], n: int)
    requires 0 <= n <= s.len(), n <= N, forall|i: int| 0 <= i < n ==> a[i] == s[i],
    ensures value(a,n) == number(s,n),
    decreases n,
{ if n > 0 { sliced_low(s,a,n-1); } }

/// One column of the difference.
pub proof fn borrowed(z: int, a: int, b: int, x: int, y: int, t: int, from: int, to: int, w: int)
    requires a-b == z-from*w, x-y-from == t-to*base(),
    ensures (a+x*w)-(b+y*w) == z+t*w-to*(w*base()),
{
    assert((x-y-from)*w == (t-to*base())*w);
    assert((x-y-from)*w == x*w-y*w-from*w) by(nonlinear_arith);
    assert((t-to*base())*w == t*w-to*(w*base())) by(nonlinear_arith);
}

pub proof fn no_borrow(c: bool, w: int)
    ensures crate::limb_steps::bit(c)*w == if c { w } else { 0 },
{ assert(1*w == w && 0*w == 0); }
}
