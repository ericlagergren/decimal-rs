//! Proofs for cuts by powers of ten with precomputed reciprocals.
use vstd::{
    arithmetic::{
        div_mod::{lemma_div_denominator, lemma_fundamental_div_mod, lemma_fundamental_div_mod_converse},
        power::{lemma_pow_adds, lemma_pow_increases, lemma_pow_positive, lemma_pow_strictly_increases, pow},
    },
    array::ArrayAdditionalSpecFns,
    prelude::{
        Seq, SpecAdd, SpecBitAnd, SpecBitOr, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul,
        SpecNeg, SpecOrd, SpecShl, SpecShr, SpecSub, int, nat, sub, verus,
    },
};

use crate::{
    cuts::{Far, Reciprocal},
    limb_loops::{above, halves_of_base, remainder_of, replaced, small, ten, two, weight_two, weights, whole},
    limb_steps::{base, bit, bounded, frame, positive, value, weight, zeros},
    limb_sums::{fused_low, grows, joins, one_power},
};

verus! {
/// The factor c and shift s of a divisor d determine every quotient below x
/// to within one unit.
pub open spec fn sound(d: int, c: int, s: int, x: int, w: int) -> bool {
    two(s) < d < 2*two(s) && c == (w*two(s))/d && 1 <= x && 2*x*d <= w*(d-two(s))
}

pub(crate) open spec fn sound_near<const N: usize>(t: Reciprocal<N>, k: int, p: int) -> bool {
    let (d,w) = (pow(10,k as nat),weight(N as int));
    value(t.divisor,N as int) == d && t.shift < 64*N && 2*d <= w
        && sound(d,value(t.factor,N as int),t.shift as int,pow(10,p as nat),w)
}

pub(crate) open spec fn sound_far<const N: usize>(t: Far<N>, k: int, p: int) -> bool {
    let (d,w) = (pow(10,k as nat),weight(N as int));
    t.shift < 128*N && 2*d <= w*w && sound(d,value(t.factor,N as int),t.shift as int,pow(10,p as nat),w)
}

/// The reciprocal covers a dividend m whose quotient is below x.
pub(crate) open spec fn covers_near<const N: usize>(t: Reciprocal<N>, x: int, m: int) -> bool {
    let (d,w) = (value(t.divisor,N as int),weight(N as int));
    t.shift < 64*N && 2*d <= w && 0 <= m < d*x && sound(d,value(t.factor,N as int),t.shift as int,x,w)
}

pub(crate) open spec fn covers_far<const N: usize>(t: Far<N>, d: int, x: int, m: int) -> bool {
    let w = weight(N as int);
    t.shift < 128*N && 2*d <= w*w && 0 <= m < d*x && sound(d,value(t.factor,N as int),t.shift as int,x,w)
}

pub open spec fn is_ten<const N: usize>(t: ([u64; N], [u64; N]), k: int) -> bool {
    whole(t.0,t.1) == pow(10,k as nat)
}

/// Consecutive powers of ten, starting with one.
pub open spec fn tens<const N: usize>(s: Seq<([u64; N], [u64; N])>) -> bool {
    forall|i: int| 0 <= i < s.len() ==> is_ten(#[trigger] s[i],i)
}

pub open spec fn ten_words(t: [u64; 20]) -> bool { forall|i: int| 0 <= i < 20 ==> t[i] == pow(10,i as nat) }

pub proof fn word_powers()
    ensures pow(10,0) == 1, forall|i: int| 0 <= i < 19 ==> #[trigger] pow(10,(i+1) as nat) == 10*pow(10,i as nat),
        forall|i: int| 0 <= i <= 19 ==> 1 <= #[trigger] pow(10,i as nat) <= 10000000000000000000,
{
    one_power();
    assert forall|i: int| 0 <= i < 19 implies #[trigger] pow(10,(i+1) as nat) == 10*pow(10,i as nat) by { ten(i as nat,(i+1) as nat); }
    assert(pow(10,19) == 10000000000000000000) by { reveal_with_fuel(pow,20); }
    assert forall|i: int| 0 <= i <= 19 implies 1 <= #[trigger] pow(10,i as nat) <= 10000000000000000000 by {
        ten(i as nat,19); if i < 19 { lemma_pow_increases(10,i as nat,19); }
    }
}

/// Multiples of one and zero, which appear with every carry.
pub proof fn units(w: int)
    ensures 1*w == w, 0*w == 0,
{ assert(1*w == w && 0*w == 0) by(nonlinear_arith); }

pub proof fn zero_limb<const N: usize>(a: [u64; N], i: int)
    requires 0 <= i < N,
    ensures (value(a,i+1) == 0) == (value(a,i) == 0 && a[i] == 0),
{
    bounded(a,i); positive(i);
    let (x,w) = (a[i] as int,weight(i));
    if x > 0 { assert(x*w > 0) by(nonlinear_arith) requires x > 0, w > 0; } else { units(w); }
}

pub proof fn masked(a: u64, b: u64, m: u64)
    ensures m == 0 ==> (a & m) | (b & !m) == b, m == 18446744073709551615 ==> (a & m) | (b & !m) == a,
{
    assert(m == 0 ==> (a & m) | (b & !m) == b) by(bit_vector);
    assert(m == 18446744073709551615 ==> (a & m) | (b & !m) == a) by(bit_vector);
}

pub proof fn quotient_bounds(a: int, d: int)
    requires 0 <= a, 1 <= d,
    ensures 0 <= a/d <= a, (a/d)*d <= a < (a/d)*d+d,
{
    lemma_fundamental_div_mod(a,d);
    let q = a/d;
    assert(d*q == q*d) by(nonlinear_arith);
    assert(0 <= q) by(nonlinear_arith) requires q*d > a-d, a >= 0, d >= 1;
    assert(q <= a) by(nonlinear_arith) requires q*d <= a, d >= 1, q >= 0;
}

pub proof fn shifted_low<const N: usize>(a: [u64; N], zero: [u64; N], s: int)
    requires value(zero,N as int) == 0, 0 <= s,
    ensures (whole(a,zero)/two(s))%weight(N as int) == value(a,N as int)/two(s),
{
    bounded(a,N as int); units(weight(N as int)); grows(0,s);
    quotient_bounds(value(a,N as int),two(s));
    small(value(a,N as int)/two(s),weight(N as int));
}

pub proof fn wide_product(a: int, b0: int, b1: int, lo: int, hi: int, mid: int, w: int)
    requires lo+hi*w == a*b0, 0 <= lo < w, 0 <= mid < w,
        mid == hi+(a*b1)%w || mid == hi+(a*b1)%w-w || mid+bit(true)*w == hi+(a*b1)%w,
    ensures lo+mid*w == (a*(b0+b1*w))%(w*w),
{
    units(w);
    lemma_fundamental_div_mod(a*b1,w);
    let y = (a*b1)%w; let k = (a*b1)/w;
    let c = if mid == hi+y { 0int } else { 1int };
    assert(a*(b0+b1*w) == a*b0+(a*b1)*w) by(nonlinear_arith);
    assert((a*b1)*w == (w*k+y)*w);
    assert((w*k+y)*w == k*(w*w)+y*w) by(nonlinear_arith);
    assert((hi+y)*w == hi*w+y*w) by(nonlinear_arith);
    assert((mid+c*w)*w == mid*w+c*(w*w)) by(nonlinear_arith);
    assert((k+c)*(w*w) == k*(w*w)+c*(w*w)) by(nonlinear_arith);
    if c == 1 { assert(mid+c*w == hi+y); } else { assert(c*w == 0) by(nonlinear_arith) requires c == 0; }
    assert(0 <= lo+mid*w < w*w) by(nonlinear_arith) requires 0 <= lo < w, 0 <= mid <= w-1;
    remainder_of(a*(b0+b1*w),lo+mid*w,k+c,w*w);
}

pub proof fn pair_difference(a0: int, a1: int, b0: int, b1: int, lo: int, hi: int, m: bool, c: bool, w: int)
    requires a0-b0 == lo-bit(m)*w, a1-b1-bit(m) == hi-bit(c)*w, 0 <= lo < w, 0 <= hi < w, c == (a1 < b1+bit(m)),
    ensures ({ let x = (a0+a1*w)-(b0+b1*w); c == (x < 0) && lo+hi*w == if x < 0 { x+w*w } else { x } }),
{
    units(w);
    let (u,v) = (bit(m),bit(c));
    assert((a1-b1-u)*w == (hi-v*w)*w);
    assert((a1-b1-u)*w == a1*w-b1*w-u*w) by(nonlinear_arith);
    assert((hi-v*w)*w == hi*w-v*(w*w)) by(nonlinear_arith);
    units(w*w);
    assert(0 <= lo+hi*w < w*w) by(nonlinear_arith) requires 0 <= lo < w, 0 <= hi <= w-1;
}

pub proof fn pair_below<const N: usize>(lo: [u64; N], hi: [u64; N])
    ensures 0 <= whole(lo,hi) < weight(N as int)*weight(N as int),
{
    bounded(lo,N as int); bounded(hi,N as int);
    let (x,y,w) = (value(lo,N as int),value(hi,N as int),weight(N as int));
    assert(0 <= x+y*w < w*w) by(nonlinear_arith) requires 0 <= x < w, 0 <= y <= w-1;
}

/// The estimate of a covered quotient is exact or one low.
pub proof fn estimate(m: int, d: int, s: int, c: int, x: int, w: int)
    requires sound(d,c,s,x,w), 0 <= m < d*x, w >= 1, 0 <= s,
    ensures ({ let n = m/two(s); let q = (n*c)/w;
        0 <= n < w && n%w == n && 0 <= q && 0 <= m-q*d < 2*d && x < w }),
{
    let t = two(s); let n = m/t; let q = (n*c)/w;
    grows(0,s);
    quotient_bounds(m,t);
    assert(w*t >= 0) by(nonlinear_arith) requires w >= 1, t >= 1;
    quotient_bounds(w*t,d);
    assert(0 <= n*c) by(nonlinear_arith) requires 0 <= n, 0 <= c;
    quotient_bounds(n*c,w);
    // The truncated dividend is below 2 x.
    assert(d*x <= (2*t)*x) by(nonlinear_arith) requires d < 2*t, x >= 1;
    assert(n < 2*x) by(nonlinear_arith) requires n*t < (2*t)*x, t >= 1;
    assert(2*x < w) by(nonlinear_arith) requires 2*x*d <= w*(d-t), t >= 1, w >= 1, d >= 1;
    small(n,w);
    // From below.
    assert((n*c)*d <= m*w) by(nonlinear_arith) requires c*d <= w*t, n*t <= m, 0 <= n, 0 <= c, w >= 1, d >= 1;
    assert((q*w)*d <= (n*c)*d) by(nonlinear_arith) requires q*w <= n*c, d >= 1;
    assert(q*d <= m) by(nonlinear_arith) requires (q*w)*d <= m*w, w >= 1;
    // From above, using the margin.
    assert(n*(c*d) >= n*(w*t-d)) by(nonlinear_arith) requires c*d >= w*t-d, 0 <= n;
    assert(n*(w*t-d) == w*(n*t)-n*d) by(nonlinear_arith);
    assert(w*(n*t) >= w*(m-t)) by(nonlinear_arith) requires n*t >= m-t, w >= 1;
    assert(n*d <= 2*x*d) by(nonlinear_arith) requires n < 2*x, d >= 1;
    assert(w*(m-t) == w*m-w*t && w*(d-t) == w*d-w*t) by(nonlinear_arith);
    assert(n*(c*d) == (n*c)*d) by(nonlinear_arith);
    assert((n*c)*d >= w*m-w*d);
    assert((n*c)*d < (q*w+w)*d) by(nonlinear_arith) requires n*c < q*w+w, d >= 1;
    assert((q*w+w)*d == w*(q*d)+w*d) by(nonlinear_arith);
    assert(w*(m-q*d) < w*(2*d)) by(nonlinear_arith) requires w*m-w*d < w*(q*d)+w*d;
    assert(m-q*d < 2*d) by(nonlinear_arith) requires w*(m-q*d) < w*(2*d), w >= 1;
}

pub proof fn high_half(lo: int, hi: int, total: int, w: int)
    requires lo+hi*w == total, 0 <= lo < w,
    ensures hi == total/w,
{ lemma_fundamental_div_mod_converse(total,w,hi,lo); }

/// The low part of the residual is all of it.
pub proof fn low_residual_of(lo: int, hi: int, q: int, d: int, w: int)
    requires 0 <= lo < w, 0 <= lo+hi*w-q*d < w,
    ensures ({ let y = (q*d)%w; 0 <= y < w && lo+hi*w-q*d == if lo-y < 0 { lo-y+w } else { lo-y } }),
{
    lemma_fundamental_div_mod(q*d,w);
    let (k,y) = ((q*d)/w,(q*d)%w);
    let r = lo+hi*w-q*d;
    assert(r == lo-y+(hi-k)*w) by(nonlinear_arith) requires r == lo+hi*w-q*d, q*d == w*k+y;
    let j = hi-k;
    assert(j == 0 || j == 1) by(nonlinear_arith) requires r == lo-y+j*w, 0 <= r < w, 0 <= lo < w, 0 <= y < w;
    units(w);
}

/// One conditional subtraction settles both results.
pub proof fn corrected(m: int, d: int, first: int, q: int, rem: int, low: bool, w: int)
    requires rem == m-first*d, 0 <= rem < 2*d, low == (rem < d), 0 <= q < w, 0 <= first, first+1 < w || rem < d,
        first < w, q == first+bit(!low) || q == first+bit(!low)-w || q+bit(true)*w == first+bit(!low),
    ensures q == m/d, m%d == if low { rem } else { rem-d },
{
    units(w); units(d);
    let z = first+bit(!low);
    let r = if low { rem } else { rem-d };
    assert(m == z*d+r) by(nonlinear_arith) requires m == first*d+rem, z == first || z == first+1, r == rem-(z-first)*d;
    lemma_fundamental_div_mod_converse(m,d,z,r);
}

/// A quotient below x leaves room to add one to a low estimate.
pub proof fn bounded_quotient(m: int, d: int, x: int, first: int, w: int)
    requires 0 <= m < d*x, d >= 1, x < w, first*d <= m,
    ensures first < x, first+1 < w || m-first*d < d,
{
    assert(first < x) by(nonlinear_arith) requires first*d <= m, m < d*x, d >= 1;
}

pub proof fn halved_shift<const N: usize>(lo: [u64; N], hi: [u64; N], zero: [u64; N], s: int)
    requires 0 < N, 0 <= s < 128*N, value(zero,N as int) == 0,
    ensures s < 64*N ==> s%(64*N) == s,
        s >= 64*N ==> s%(64*N) == s-64*N && whole(hi,zero)/two(s-64*N) == whole(lo,hi)/two(s),
{
    let w = weight(N as int);
    if s < 64*N { small(s,64*N); } else {
        lemma_fundamental_div_mod_converse(s,64*N,1,s-64*N);
        units(w); weight_two(N as int); joins(64*N,s-64*N);
        bounded(lo,N as int); bounded(hi,N as int); pair_below(lo,hi);
        lemma_fundamental_div_mod_converse(whole(lo,hi),w,value(hi,N as int),value(lo,N as int));
        lemma_div_denominator(whole(lo,hi),w,two(s-64*N));
    }
}
}

verus! {
/// What remains of 16 a below limb i once the bits shifted out of it are
/// accounted for above.
pub open spec fn below_nibble<const N: usize>(a: [u64; N], i: int) -> int {
    16*value(a,i)-(if i <= 0 { 0 } else { above(a[i-1] as int,4) })*weight(i)
}

proof fn four()
    ensures two(4) == 16,
{ vstd::arithmetic::power2::lemma2_to64(); }

pub proof fn nibble_start<const N: usize>(a: [u64; N], n: int)
    requires 0 <= n <= N,
    ensures ({ let r = if n == 0 { 0u64 } else { a[n-1] >> 60 };
        r < 16 && 16*value(a,n) == r*weight(n)+below_nibble(a,n) && (value(a,n)-value(a,n))*16000000000000000000 == 0 }),
{
    units(weight(n));
    if n > 0 {
        let x = a[n-1];
        fused_low(x,x,4);
        assert(x >> ((64-4) as u32) == x >> 60);
        assert(x >> 60 < 16) by(bit_vector);
    }
}

pub proof fn nibble<const N: usize>(a: [u64; N], i: int, low: u64)
    requires 0 <= i < N, low == a[i] << 4 | (if i > 0 { a[i-1] >> 60 } else { 0 }),
    ensures below_nibble(a,i+1) == below_nibble(a,i)+low*weight(i),
{
    let y = if i > 0 { a[i-1] } else { 0u64 };
    let (x,w) = (a[i],weight(i));
    assert(0u64 >> 60 == 0) by(bit_vector);
    fused_low(x,y,4); four();
    assert(y >> ((64-4) as u32) == y >> 60);
    let (up,down) = (above(x as int,4),above(y as int,4));
    assert((low+up*base())*w == (x*16+down)*w);
    assert((low+up*base())*w == low*w+up*(w*base())) by(nonlinear_arith);
    assert((x*16+down)*w == 16*(x*w)+down*w) by(nonlinear_arith);
}

pub proof fn nibble_step(before: int, low: int, old: int, x: int, w: int)
    ensures (x-old)*w == x*w-old*w,
{ assert((x-old)*w == x*w-old*w) by(nonlinear_arith); }

pub proof fn nibble_end<const N: usize>(a: [u64; N], q: int, v: int, rem: u64)
    requires 16*v == (q-value(a,0))*16000000000000000000+rem*weight(0)+below_nibble(a,0), rem < 16000000000000000000,
    ensures v == q*1000000000000000000+(rem >> 4), rem >> 4 < 1000000000000000000,
{
    one_power(); units(1);
    assert(rem >> 4 == rem/16) by(bit_vector);
    assert(rem*1 == rem);
}

pub proof fn slot(at: int, n: int)
    requires 0 < n, 0 <= at < 2*n,
    ensures at < n ==> at/n == 0 && at%n == at, at >= n ==> at/n == 1 && at%n == at-n,
{
    if at < n { lemma_fundamental_div_mod_converse(at,n,0,at); } else { lemma_fundamental_div_mod_converse(at,n,1,at-n); }
}

/// One bit within a word.
proof fn bit_word(s: u32)
    requires s < 64,
    ensures 1u64 << s == two(s as int),
{
    halves_of_base(s as int); halves_of_base(63);
    grows(s as int,63); vstd::arithmetic::power2::lemma2_to64();
    assert(two(63) == 9223372036854775808) by(nonlinear_arith) requires two(63)*two(1) == base(), two(1) == 2;
    assert(1*vstd::arithmetic::power2::pow2(s as nat) <= 18446744073709551615);
    vstd::bits::lemma_u64_shl_is_mul(1,s as u64);
}

/// The only nonzero limb determines the value.
proof fn lone<const N: usize>(zero: [u64; N], a: [u64; N], k: int)
    requires 0 <= k < N, value(zero,N as int) == 0, zero[k] == 0, forall|i: int| 0 <= i < N && i != k ==> zero[i] == a[i],
    ensures value(a,N as int) == a[k]*weight(k),
{ replaced(zero,a,k,N as int); }

proof fn bit_weight(s: int)
    requires 0 <= s,
    ensures two(s%64)*weight(s/64) == two(s), 0 <= s%64 < 64,
{
    weight_two(s/64); joins(s%64,64*(s/64));
}

pub proof fn array_bit<const N: usize>(zero: [u64; N], a: [u64; N], s: u32)
    requires s < 64*N, value(zero,N as int) == 0, zero[s as int/64] == 0, a[s as int/64] == 1u64 << (s%64),
        forall|i: int| 0 <= i < N && i != s as int/64 ==> zero[i] == a[i],
    ensures value(a,N as int) == two(s as int),
{ lone(zero,a,s as int/64); bit_word(s%64); bit_weight(s as int); }

pub proof fn pair_bit<const N: usize>(zero: [u64; N], lo: [u64; N], hi: [u64; N], s: u32)
    requires 0 < N, s < 128*N, forall|i: int| 0 <= i < N ==> zero[i] == 0, ({ let k = s as int/64;
        if k < N { hi == zero && lo[k] == 1u64 << (s%64) && forall|i: int| 0 <= i < N && i != k ==> lo[i] == 0 }
        else { lo == zero && hi[k-N] == 1u64 << (s%64) && forall|i: int| 0 <= i < N && i != k-N ==> hi[i] == 0 } }),
    ensures whole(lo,hi) == two(s as int),
{
    let (k,w) = (s as int/64,weight(N as int));
    zeros(zero,0,N as int); units(w); bit_word(s%64); bit_weight(s as int);
    if k < N { lone(zero,lo,k); } else {
        lone(zero,hi,k-N); weights(k-N,N as int);
        let (x,v) = (two(s as int%64),weight(k-N));
        assert((x*v)*w == x*(v*w)) by(nonlinear_arith);
    }
}

pub open spec fn triple<const N: usize>(a: [[u64; N]; 3]) -> int {
    let w = weight(N as int);
    value(a[0],N as int)+value(a[1],N as int)*w+value(a[2],N as int)*(w*w)
}

pub proof fn single_bit<const N: usize>(empty: [[u64; N]; 3], a: [[u64; N]; 3], s: u32)
    requires 0 < N, s < 128*N, forall|i: int, j: int| 0 <= i < 3 && 0 <= j < N ==> #[trigger] empty[i][j] == 0, ({
        let at = s as int/64; let (r,c) = (1+at/(N as int),at%(N as int));
        a[r][c] == 1u64 << (s%64) && (forall|i: int| 0 <= i < 3 && i != r ==> a[i] == empty[i])
            && forall|j: int| 0 <= j < N && j != c ==> a[r][j] == empty[r][j] }),
    ensures triple(a) == weight(N as int)*two(s as int), weight(N as int)*two(s as int) >= 0,
        triple(a) == (weight(N as int)*two(s as int))/pow(10,0),
{
    let at = s as int/64; let n = N as int; let w = weight(n);
    slot(at,n);
    let (r,c) = (1+at/n,at%n);
    assert forall|i: int| 0 <= i < 3 implies value(#[trigger] empty[i],n) == 0 by {
        assert forall|j: int| 0 <= j < n implies empty[i][j] == 0 by {}
        zeros(empty[i],0,n);
    }
    assert(value(empty[0],n) == 0 && value(empty[1],n) == 0 && value(empty[2],n) == 0);
    assert(empty[r][c] == 0);
    lone(empty[r],a[r],c);
    bit_word(s%64); bit_weight(s as int); units(w); units(w*w); one_power(); grows(0,s as int); positive(n);
    let (x,v) = (two(s as int%64),weight(c));
    if at < n {
        assert((x*v)*w == w*(x*v)) by(nonlinear_arith);
    } else {
        weights(c,n);
        assert((x*v)*(w*w) == w*(x*(v*w))) by(nonlinear_arith);
    }
    assert(w*two(s as int) >= 0) by(nonlinear_arith) requires w >= 1, two(s as int) >= 1;
}

/// Three divisions by one word divide all three parts.
pub proof fn three_parts(a0: int, a1: int, a2: int, lo: int, mid: int, hi: int, r2: int, r1: int, r0: int, d: int, w: int)
    requires 0*w+a2 == hi*d+r2, r2*w+a1 == mid*d+r1, r1*w+a0 == lo*d+r0,
    ensures a0+a1*w+a2*(w*w) == (lo+mid*w+hi*(w*w))*d+r0,
{
    units(w);
    assert(a2*(w*w) == (hi*(w*w))*d+(r2*w)*w) by(nonlinear_arith) requires a2 == hi*d+r2;
    assert((r2*w+a1)*w == (mid*d+r1)*w);
    assert((r2*w+a1)*w == (r2*w)*w+a1*w) by(nonlinear_arith);
    assert((mid*d+r1)*w == (mid*w)*d+r1*w) by(nonlinear_arith);
    assert((lo+mid*w+hi*(w*w))*d == lo*d+(mid*w)*d+(hi*(w*w))*d) by(nonlinear_arith);
}

/// A floor of a floor is the floor by the product.
pub proof fn repeated(total: int, before: int, after: int, r: int, done: nat, step: nat)
    requires total >= 0, before == total/pow(10,done), before == after*pow(10,step)+r, 0 <= r < pow(10,step),
    ensures after == total/pow(10,(done+step) as nat),
{
    joins(done as int,step as int);
    lemma_fundamental_div_mod_converse(before,pow(10,step),after,r);
    lemma_div_denominator(total,pow(10,done),pow(10,step));
}

pub proof fn only_first<const N: usize>(a: [[u64; N]; 3])
    requires value(a[1],N as int) == 0, value(a[2],N as int) == 0,
    ensures triple(a) == value(a[0],N as int),
{ units(weight(N as int)); units(weight(N as int)*weight(N as int)); }

pub proof fn first_power<const N: usize>()
    ensures forall|a: [u64; N], b: [u64; N]| N > 0 && a[0] == 1 && (forall|i: int| 1 <= i < N ==> a[i] == 0)
        && value(b,N as int) == 0 ==> #[trigger] whole(a,b) == pow(10,0),
{
    assert forall|a: [u64; N], b: [u64; N]| N > 0 && a[0] == 1 && (forall|i: int| 1 <= i < N ==> a[i] == 0)
        && value(b,N as int) == 0 implies #[trigger] whole(a,b) == pow(10,0) by { one_word(a); units(weight(N as int)); }
}

pub proof fn one_word<const N: usize>(a: [u64; N])
    requires N > 0, a[0] == 1, forall|i: int| 1 <= i < N ==> a[i] == 0,
    ensures value(a,N as int) == 1, pow(10,0) == 1,
{ zeros(a,1,N as int); crate::limb_steps::single(a); one_power(); }

pub proof fn next_power<const N: usize>(prev: ([u64; N], [u64; N]), next: ([u64; N], [u64; N]), mid: int, i: int)
    requires 1 <= i, is_ten(prev,i-1), value(prev.0,N as int)*10+0 == value(next.0,N as int)+mid*weight(N as int),
        value(prev.1,N as int)*10+mid == value(next.1,N as int)+0*weight(N as int),
    ensures is_ten(next,i),
{
    let w = weight(N as int);
    units(w); ten((i-1) as nat,i as nat);
    let (a,b) = (value(prev.1,N as int),value(next.1,N as int));
    assert((a*10+mid)*w == b*w);
    assert((a*10+mid)*w == 10*(a*w)+mid*w) by(nonlinear_arith);
}

pub proof fn four_times<const N: usize>(s: Seq<([u64; N], [u64; N])>, p: int, most: int)
    requires tens(s), 0 <= p < s.len(), value(s[p].1,N as int) == 0, value(s[p].0,N as int)*4+0 == most+0*weight(N as int),
    ensures most == 4*pow(10,p as nat),
{ units(weight(N as int)); assert(is_ten(s[p],p)); }

/// The bit length of both halves together.
pub open spec fn has_bits(v: int, n: int) -> bool { v < two(n) && (v == 0 ==> n == 0) && (v != 0 ==> n >= 1 && two(n-1) <= v) }

pub proof fn power_bits<const N: usize>(lo: [u64; N], hi: [u64; N], n: int)
    requires value(hi,N as int) == 0 ==> has_bits(value(lo,N as int),n),
        value(hi,N as int) != 0 ==> has_bits(value(hi,N as int),n-64*N), n >= 0,
    ensures has_bits(whole(lo,hi),n),
{
    let (x,y,w) = (value(lo,N as int),value(hi,N as int),weight(N as int));
    units(w); bounded(lo,N as int); bounded(hi,N as int); weight_two(N as int);
    if y != 0 {
        let k = n-64*N;
        joins(k,64*N); joins(k-1,64*N);
        assert(two(k-1)*w <= x+y*w < two(k)*w) by(nonlinear_arith) requires two(k-1) <= y <= two(k)-1, 0 <= x < w;
        grows(0,n-1);
    }
}

/// The checked ratio proves the margin of a far divisor.
pub proof fn far_margin<const N: usize>(over0: [u64; N], over1: [u64; N], zero: [u64; N], ratio: int, d: int, s: int, x: int)
    requires 0 < N, 0 <= s, s+2 < 128*N, x >= 1, value(zero,N as int) == 0, two(s) <= d < two(s+1),
        whole(over0,over1) == d-two(s), ratio >= 4*x,
        ratio == if s < 64*N { (whole(zero,over0)/two(s))%weight(N as int) }
            else { (whole(over0,over1)/two(s-64*N))%weight(N as int) },
    ensures two(s) < d < 2*two(s), 2*x*d <= weight(N as int)*(d-two(s)), 2*d <= weight(N as int)*weight(N as int),
{
    let (w,t,e) = (weight(N as int),two(s),d-two(s));
    let (e0,e1) = (value(over0,N as int),value(over1,N as int));
    joins(s,1); joins(s,2); weight_two(N as int); joins(64*N,64*N); grows(s+2,128*N);
    assert(two(1) == 2 && two(2) == 4) by { vstd::arithmetic::power2::lemma2_to64(); }
    assert(two(s+1) == 2*t) by(nonlinear_arith) requires two(s+1) == t*two(1), two(1) == 2;
    assert(two(s+2) == 4*t) by(nonlinear_arith) requires two(s+2) == t*two(2), two(2) == 4;
    bounded(over0,N as int); bounded(over1,N as int); units(w); positive(N as int); grows(0,s);
    let k = if s < 64*N { e0*w } else { e };
    let m = if s < 64*N { t } else { two(s-64*N) };
    if s < 64*N {
        grows(s+1,64*N);
        if e1 != 0 { assert(e1*w >= w) by(nonlinear_arith) requires e1 >= 1, w >= 1; }
        assert(e == e0);
        assert(e0*w >= 0) by(nonlinear_arith) requires e0 >= 0, w >= 1;
    } else { grows(0,s-64*N); joins(64*N,s-64*N); }
    quotient_bounds(k,m);
    quotient_bounds(k/m,w);
    lemma_fundamental_div_mod(k/m,w);
    assert(ratio <= k/m);
    assert(ratio*m <= k) by(nonlinear_arith) requires ratio <= k/m, (k/m)*m <= k, m >= 1;
    assert(ratio*t <= e*w) by {
        if s >= 64*N { assert((ratio*m)*w <= e*w) by(nonlinear_arith) requires ratio*m <= e, w >= 1;
            assert((ratio*m)*w == ratio*(w*m)) by(nonlinear_arith); }
    }
    assert((4*x)*t <= ratio*t) by(nonlinear_arith) requires 4*x <= ratio, t >= 1;
    assert((4*x)*t > 0) by(nonlinear_arith) requires x >= 1, t >= 1;
    if e == 0 { units(w); }
    assert(2*x*d <= (4*x)*t) by(nonlinear_arith) requires d < 2*t, x >= 1;
    assert(e*w == w*e) by(nonlinear_arith);
}

/// The checked products prove the margin of a near divisor.
pub proof fn near_margin(d: int, s: int, n: int, x: int, small0: int, small1: int, large0: int, large1: int)
    requires 0 < n, 0 <= s, s+1 < 64*n, two(s) <= d < two(s+1), 1000*x < weight(n), x >= 1,
        two(s)*500+0 == small0+small1*weight(n), d*499+0 == large0+large1*weight(n),
        0 <= small0 < weight(n), 0 <= large0 < weight(n), 
        small1 < large1 || (small1 == large1 && large0 >= small0),
    ensures two(s) < d < 2*two(s), 2*x*d <= weight(n)*(d-two(s)), 2*d <= weight(n),
{
    let (w,t) = (weight(n),two(s));
    joins(s,1); joins(s,2); weight_two(n); grows(s+2,64*n); grows(0,s);
    assert(two(1) == 2 && two(2) == 4) by { vstd::arithmetic::power2::lemma2_to64(); }
    assert(two(s+1) == 2*t) by(nonlinear_arith) requires two(s+1) == t*two(1), two(1) == 2;
    assert(two(s+2) == 4*t) by(nonlinear_arith) requires two(s+2) == t*two(2), two(2) == 4;
    if small1 < large1 {
        assert(large1*w >= small1*w+w) by(nonlinear_arith) requires large1 >= small1+1, w >= 1;
    }
    assert(500*t <= 499*d);
    assert(500*(d-t) >= d);
    assert(500*(w*(d-t)) >= w*d) by(nonlinear_arith) requires 500*(d-t) >= d, w >= 1;
    assert(w*d >= (1000*x)*d) by(nonlinear_arith) requires w >= 1000*x, d >= 1;
    assert((1000*x)*d == 500*(2*x*d)) by(nonlinear_arith);
}

pub proof fn shifted_eighteen(x: u32)
    ensures x >> 18 == x/262144,
{ assert(x >> 18 == x/262144) by(bit_vector); }

/// The estimate from the bit length n is the digit count or one less.
spec fn estimated(n: int) -> bool {
    let k = n*78913/262144;
    two(n) <= pow(10,(k+1) as nat) && (k > 0 ==> pow(10,(k-1) as nat) <= two(n-1))
}
spec fn scale_of(n: int) -> int { n*78913/262144 }

/// Check consecutive lengths from n on, carrying t = 2^n and p = 10^k along.
spec fn march(n: int, t: int, p: int, left: nat) -> bool decreases left {
    left == 0 || (t <= 10*p && p <= 5*t
        && march(n+1,2*t,if scale_of(n+1) == scale_of(n) { p } else { 10*p },(left-1) as nat))
}

proof fn marched(n: int, t: int, p: int, left: nat, i: int)
    requires 1 <= n, march(n,t,p,left), t == two(n), p == pow(10,scale_of(n) as nat), n <= i < n+left,
    ensures estimated(i),
    decreases left,
{
    let k = scale_of(n);
    ten(k as nat,(k+1) as nat);
    joins(n,1); joins(n-1,1);
    assert(two(1) == 2) by { vstd::arithmetic::power2::lemma2_to64(); }
    assert(two(n) == 2*two(n-1)) by(nonlinear_arith) requires two(n) == two(n-1)*two(1), two(1) == 2;
    assert(two(n+1) == 2*two(n)) by(nonlinear_arith) requires two(n+1) == two(n)*two(1), two(1) == 2;
    assert(k == n*78913/262144);
    if i == n {
        if k > 0 {
            ten((k-1) as nat,k as nat);
            assert(((k-1) as nat+1) as nat == k as nat);
        }
        assert((k as nat+1) as nat == (k+1) as nat);
    } else {
        assert(scale_of(n+1) == k || scale_of(n+1) == k+1);
        marched(n+1,2*t,if scale_of(n+1) == k { p } else { 10*p },(left-1) as nat,i);
    }
}

proof fn estimates(n: int)
    requires 1 <= n <= 1024,
    ensures estimated(n),
{
    vstd::arithmetic::power2::lemma2_to64(); one_power();
    assert(march(1,2,1,256)) by(compute_only);
    assert(march(257,two(257),pow(10,77),256)) by(compute_only);
    assert(march(513,two(513),pow(10,154),256)) by(compute_only);
    assert(march(769,two(769),pow(10,231),256)) by(compute_only);
    if n < 257 { marched(1,2,1,256,n); }
    else if n < 513 { marched(257,two(257),pow(10,77),256,n); }
    else if n < 769 { marched(513,two(513),pow(10,154),256,n); }
    else { marched(769,two(769),pow(10,231),256,n); }
}

/// The table reaches the estimate for the longest value of 2N limbs.
pub open spec fn complete(n: int, len: int) -> bool { 128*n*78913/262144 < len }

/// Bounds of every value of 2N limbs for a complete table.
pub proof fn longest<const N: usize>(lo: [u64; N], hi: [u64; N], len: int)
    requires 0 < N <= 8, complete(N as int,len),
    ensures 0 <= whole(lo,hi) < pow(10,len as nat),
{
    let k = 128*N*78913/262144;
    pair_below(lo,hi); weight_two(N as int); joins(64*N,64*N); estimates(128*N);
    lemma_pow_increases(10,(k+1) as nat,len as nat);
}

pub proof fn digit_estimate<const N: usize>(lo: [u64; N], hi: [u64; N], n: int, len: int)
    requires 0 < N <= 8, 0 <= n <= 1024, value(hi,N as int) == 0 ==> has_bits(value(lo,N as int),n),
        value(hi,N as int) != 0 ==> has_bits(value(hi,N as int),n-64*N),
        1 <= len, whole(lo,hi) < pow(10,(len-1) as nat) || complete(N as int,len),
    ensures ({ let (k,v) = (n*78913/262144,whole(lo,hi));
        0 <= k < len && v < pow(10,(k+1) as nat) && (k > 0 ==> pow(10,(k-1) as nat) <= v)
            && (pow(10,k as nat) <= v && v < pow(10,(len-1) as nat) ==> k+1 < len) }),
{
    power_bits(lo,hi,n);
    let (k,v) = (n*78913/262144,whole(lo,hi));
    one_power();
    if n == 0 { ten(0,0); } else {
        estimates(n);
        weight_two(N as int); joins(64*N,64*N); pair_below(lo,hi);
        if n-1 >= 128*N { grows(128*N,n-1); }
        if k >= len && v < pow(10,(len-1) as nat) { lemma_pow_increases(10,(len-1) as nat,(k-1) as nat); }
        if pow(10,k as nat) <= v && v < pow(10,(len-1) as nat) && k+1 >= len { lemma_pow_increases(10,(len-1) as nat,k as nat); }
    }
}
}
