//! Proofs for products, shifts and long division over whole arrays of limbs.
use vstd::{
    arithmetic::div_mod::{lemma_fundamental_div_mod, lemma_fundamental_div_mod_converse},
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecBitAnd, SpecBitOr, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecNeg,
        SpecOrd, SpecShl, SpecShr, SpecSub, int, nat, sub, verus,
    },
};

use crate::limb_steps::{base, bounded, inverts, positive, product, value, weight, zeros};

verus! {
/// Low and high halves as one integer.
pub open spec fn whole<const N: usize>(lo: [u64; N], hi: [u64; N]) -> int {
    value(lo,N as int)+value(hi,N as int)*weight(N as int)
}

/// Limb i of the two halves.
pub open spec fn limb<const N: usize>(lo: [u64; N], hi: [u64; N], i: int) -> int {
    if i < N { lo[i] as int } else if i < 2*N { hi[i-N] as int } else { 0 }
}

/// Changing one limb changes the value by the difference in its column.
pub proof fn replaced<const N: usize>(a: [u64; N], c: [u64; N], k: int, n: int)
    requires 0 <= k < N, 0 <= n <= N, forall|i: int| 0 <= i < N && i != k ==> a[i] == c[i],
    ensures value(c,n) == value(a,n)+(if k < n { (c[k]-a[k])*weight(k) } else { 0 }),
    decreases n,
{
    if n > 0 {
        replaced(a,c,k,n-1);
        if k == n-1 {
            assert((c[k]-a[k])*weight(k) == c[k]*weight(k)-a[k]*weight(k)) by(nonlinear_arith);
        }
    }
}

pub proof fn weights(n: int, m: int)
    requires 0 <= n, 0 <= m,
    ensures weight(n+m) == weight(n)*weight(m),
    decreases m,
{
    if m > 0 {
        weights(n,m-1);
        assert((weight(n)*weight(m-1))*base() == weight(n)*(weight(m-1)*base())) by(nonlinear_arith);
    } else {
        assert(weight(n)*1 == weight(n)) by(nonlinear_arith);
    }
}

/// The two halves after one limb of a product changes.
pub proof fn replaced_whole<const N: usize>(lo: [u64; N], hi: [u64; N], lo2: [u64; N], hi2: [u64; N], k: int)
    requires 0 <= k < 2*N, forall|i: int| 0 <= i < N && i != k ==> lo[i] == lo2[i],
        forall|i: int| 0 <= i < N && i+N != k ==> hi[i] == hi2[i],
    ensures whole(lo2,hi2) == whole(lo,hi)+(limb(lo2,hi2,k)-limb(lo,hi,k))*weight(k),
{
    if k < N {
        replaced(lo,lo2,k,N as int);
        crate::limb_steps::frame(hi,hi2,N as int);
    } else {
        crate::limb_steps::frame(lo,lo2,N as int);
        replaced(hi,hi2,k-N,N as int);
        weights(k-N,N as int);
        let (x,w,m,v) = (hi2[k-N]-hi[k-N],weight(k-N),weight(N as int),value(hi,N as int));
        assert((v+x*w)*m == v*m+x*(w*m)) by(nonlinear_arith);
    }
}

/// One step of the inner loop adds one column.
pub proof fn product_step(s: int, s2: int, c: int, c2: int, old: int, x: int, a: int, b: int, w: int,
    w2: int, p: int, wj: int, wi: int, total: int)
    requires a*b+old+c == x+c2*base(), s2 == s+(x-old)*w, w2 == w*base(), w == wi*wj,
        s+c*w == total+(p*b)*wi,
    ensures s2+c2*w2 == total+((p+a*wj)*b)*wi,
{
    assert((x-old)*w+(c2*base())*w == (a*b+c)*w) by(nonlinear_arith) requires a*b+old+c == x+c2*base();
    assert((c2*base())*w == c2*w2) by(nonlinear_arith) requires w2 == w*base();
    assert((a*b+c)*w == (a*b)*w+c*w) by(nonlinear_arith);
    assert((a*b)*w == ((a*wj)*b)*wi) by(nonlinear_arith) requires w == wi*wj;
    assert(((p+a*wj)*b)*wi == (p*b)*wi+((a*wj)*b)*wi) by(nonlinear_arith);
}

/// The outer loop has multiplied by one more limb.
pub proof fn product_row(x: int, y: int, b: int, w: int)
    ensures x*(y+b*w) == x*y+(x*b)*w,
{ assert(x*(y+b*w) == x*y+(x*b)*w) by(nonlinear_arith); }

pub proof fn columns_fit(a: int, b: int, old: int, c: int)
    requires 0 <= a < base(), 0 <= b < base(), 0 <= old < base(), 0 <= c < base(),
    ensures 0 <= a*b, 0 <= a*b+old+c < base()*base(),
{ product(a,b,base()); }

/// Limbs of the factor that a truncated row drops only add multiples of
/// the whole weight.
pub proof fn dropped<const N: usize>(a: [u64; N], n: int) -> (k: int)
    requires 0 <= n <= N,
    ensures value(a,N as int) == value(a,n)+k*weight(n),
    decreases N-n,
{
    if n == N { 0 } else {
        let k = dropped(a,n+1);
        assert(k*(weight(n)*base())+a[n]*weight(n) == (k*base()+a[n])*weight(n)) by(nonlinear_arith);
        k*base()+a[n]
    }
}

/// Finish a truncated row, with multiples of the weight kept apart.
pub proof fn truncated_row(x: int, y: int, b: int, wi: int, z0: int, z: int, c: int, k: int, rest: int,
    p: int, wn: int, w: int) -> (next: int)
    requires x*y == z0+k*w, x == p+rest*wn, w == wi*wn, z+c*w == z0+(p*b)*wi,
    ensures x*(y+b*wi) == z+next*w,
{
    product_row(x,y,b,wi);
    assert((x*b)*wi == (p*b)*wi+(rest*b)*w) by(nonlinear_arith) requires x == p+rest*wn, w == wi*wn;
    assert((c+k+rest*b)*w == c*w+k*w+(rest*b)*w) by(nonlinear_arith);
    c+k+rest*b
}

pub proof fn remainder_of(x: int, z: int, k: int, w: int)
    requires x == z+k*w, 0 <= z < w,
    ensures z == x%w, k == x/w,
{ lemma_fundamental_div_mod_converse(x,w,k,z); }
}

use vstd::{
    arithmetic::{
        div_mod::{lemma_div_denominator, lemma_mod_multiples_vanish},
        power2::{lemma2_to64, lemma_pow2_adds, lemma_pow2_pos, lemma_pow2_strictly_increases, pow2},
    },
    bits::{
        lemma_u64_shr_is_div, lemma_u128_low_bits_mask_is_mod, lemma_u128_shl_is_mul,
        lemma_u128_shr_is_div, low_bits_mask,
    },
    std_specs::bits::{
        axiom_u64_leading_zeros, axiom_u128_leading_zeros, u64_leading_zeros, u128_leading_zeros,
    },
};

use crate::limb_steps::halves;

verus! {
pub open spec fn two(s: int) -> int { pow2(s as nat) as int }
/// Bits of a limb that a left shift by s moves into the next limb.
pub open spec fn above(x: int, s: int) -> int { x*two(s)/base() }

/// 2^s and 2^(64 - s) multiply to the base.
pub proof fn halves_of_base(s: int)
    requires 0 <= s <= 64,
    ensures two(s)*two(64-s) == base(), 1 <= two(s) <= base(), two(0) == 1, two(64) == base(),
{
    lemma2_to64();
    lemma_pow2_adds(s as nat,(64-s) as nat);
    lemma_pow2_pos(s as nat); lemma_pow2_pos((64-s) as nat);
    let (p,q) = (two(s),two(64-s));
    assert(p <= base()) by(nonlinear_arith) requires p*q == base(), q >= 1, p >= 1;
}

pub proof fn weight_two(n: int)
    requires 0 <= n,
    ensures weight(n) == two(64*n),
    decreases n,
{
    lemma2_to64();
    if n > 0 { weight_two(n-1); lemma_pow2_adds((64*(n-1)) as nat,64); }
}

/// A multiple of p below a multiple of p leaves room for less than p.
pub proof fn aligned(x: int, y: int, p: int, q: int)
    requires p >= 1, q >= 1, 0 <= x, 0 <= y < p,
    ensures (x*p+y)/(p*q) == (x*p)/(p*q), (x*p+y)%(p*q) == (x*p)%(p*q)+y, (x*p)%(p*q) == (x%q)*p,
        (x*p)/(p*q) == x/q, (x%q)*p <= p*q-p,
{
    lemma_fundamental_div_mod(x,q);
    let (k,r,m) = (x/q,x%q,p*q);
    assert(m >= 1) by(nonlinear_arith) requires m == p*q, p >= 1, q >= 1;
    assert(x*p == k*m+r*p) by(nonlinear_arith) requires x == q*k+r, m == p*q;
    assert(0 <= r*p <= m-p) by(nonlinear_arith) requires 0 <= r <= q-1, m == p*q, p >= 1;
    lemma_fundamental_div_mod_converse(x*p,m,k,r*p);
    lemma_fundamental_div_mod_converse(x*p+y,m,k,r*p+y);
}

/// One limb of a left shift.
pub proof fn fused(x: u64, low: u64, s: u32)
    requires s < 64,
    ensures ((x << s) | ((low >> 1) >> ((63-s) as u32)))+above(x as int,s as int)*base()
        == x*two(s as int)+above(low as int,s as int),
        0 <= above(low as int,s as int) < two(s as int), 0 <= above(x as int,s as int),
{
    let p = two(s as int); let t = (63-s) as u32;
    halves_of_base(s as int);
    let u = ((x as u128) << s) | (((low as u128) << s) >> 64);
    assert(u as u64 == (x << s) | ((low >> 1) >> t)) by(bit_vector)
        requires s < 64, t == sub(63,s), u == ((x as u128) << s) | (((low as u128) << s) >> 64);
    assert(u == ((x as u128) << s)+(((low as u128) << s) >> 64)) by(bit_vector)
        requires s < 64, u == ((x as u128) << s) | (((low as u128) << s) >> 64);
    assert(0 <= x*p <= (base()-1)*base()) by(nonlinear_arith) requires 0 <= x <= base()-1, 0 <= p <= base();
    assert(0 <= low*p <= (base()-1)*base()) by(nonlinear_arith) requires 0 <= low <= base()-1, 0 <= p <= base();
    lemma_u128_shl_is_mul(x as u128,s as u128);
    lemma_u128_shl_is_mul(low as u128,s as u128);
    halves((low as u128) << s);
    halves(u);
    lemma_fundamental_div_mod(low*p,base());
    assert(above(low as int,s as int) < p) by(nonlinear_arith)
        requires low*p == base()*above(low as int,s as int)+(low*p)%base(), 0 <= (low*p)%base(), low <= base()-1, p >= 1;
    aligned(x as int,above(low as int,s as int),p,two(64-s));
    lemma_fundamental_div_mod(u as int,base());
}

/// A left shift within a machine word pair drops the high bits.
pub proof fn shifted_pair(x: u128, s: u32)
    requires s < 128,
    ensures (x << s) == (x*two(s as int))%(base()*base()), two(s as int)*two(128-s) == base()*base(),
        two(s as int) >= 1, two(128-s) >= 1,
{
    lemma2_to64();
    lemma_pow2_adds(64,64);
    lemma_pow2_adds(s as nat,(128-s) as nat);
    lemma_pow2_pos(s as nat); lemma_pow2_pos((128-s) as nat);
    let (p,q,m) = (two(s as int),two(128-s),base()*base());
    let all = 340282366920938463463374607431768211455u128;
    lemma_u128_shr_is_div(all,s as u128);
    assert(all >> s == q-1) by {
        assert(all == (q-1)*p+(p-1)) by(nonlinear_arith) requires p*q == m, all == m-1;
        lemma_fundamental_div_mod_converse(all as int,p,q-1,p-1);
    }
    let y = x & (all >> s);
    if s == 0 {
        assert(y == x) by(bit_vector) requires s == 0, y == x & (340282366920938463463374607431768211455u128 >> s);
        assert(q == m) by(nonlinear_arith) requires p*q == m, p == 1;
        lemma_fundamental_div_mod_converse(x as int,q,0,x as int);
        assert(y == x as int%q);
    } else {
        let n = (128-s) as nat;
        lemma_u128_low_bits_mask_is_mod(x,n);
        lemma_pow2_strictly_increases(0,s as nat);
        assert(q < m) by(nonlinear_arith) requires p*q == m, p >= 2, q >= 1;
        assert(low_bits_mask(n) == q-1);
        assert((low_bits_mask(n) as u128) == all >> s);
        assert(y == x as int%q);
    }
    assert(y == x as int%q);
    assert(x << s == y << s) by(bit_vector) requires s < 128, y == x & (340282366920938463463374607431768211455u128 >> s);
    aligned(x as int,0,p,q);
    lemma_u128_shl_is_mul(y,s as u128);
}

/// Shift every limb and carry into the next.
pub proof fn shift_step(z: int, p: int, a: int, from: int, to: int, x: int, y: int, w: int, first: int)
    requires z+from*w == a*p+first, y+to*base() == x*p+from,
    ensures z+y*w+to*(w*base()) == (a+x*w)*p+first,
{
    assert((y+to*base())*w == (x*p+from)*w);
    assert((y+to*base())*w == y*w+to*(w*base())) by(nonlinear_arith);
    assert((x*p+from)*w == (x*w)*p+from*w) by(nonlinear_arith);
    assert((a+x*w)*p == a*p+(x*w)*p) by(nonlinear_arith);
}

/// Moving whole limbs up multiplies by their weight and drops the top.
pub proof fn moved<const N: usize>(a: [u64; N], z: [u64; N], skip: int, n: int)
    requires 0 <= skip <= n <= N, forall|j: int| 0 <= j < skip ==> z[j] == 0,
        forall|j: int| skip <= j < N ==> z[j] == a[j-skip],
    ensures value(z,n) == value(a,n-skip)*weight(skip),
    decreases n,
{
    if n == skip {
        zeros(z,0,n);
    } else {
        moved(a,z,skip,n-1);
        weights(n-1-skip,skip);
        let (v,x,w,m) = (value(a,n-1-skip),a[n-1-skip] as int,weight(n-1-skip),weight(skip));
        assert((v+x*w)*m == v*m+x*(w*m)) by(nonlinear_arith);
    }
}

/// A shift by whole limbs and then by bits, modulo the weight.
pub proof fn shift_total<const N: usize>(a: [u64; N], moved: int, z: int, top: int, skip: int, s: int)
    requires 0 <= skip <= N, 0 <= s < 64, moved == value(a,N-skip)*weight(skip),
        z+top*weight(N as int) == moved*two(s), 0 <= z < weight(N as int),
    ensures z == (value(a,N as int)*two(64*skip+s))%weight(N as int),
{
    let k = dropped(a,N-skip);
    weight_two(skip); weights(N-skip,skip);
    lemma_pow2_adds((64*skip) as nat,s as nat);
    let (v,m,p,w) = (value(a,N-skip),weight(skip),two(s),weight(N-skip));
    let total = weight(N as int);
    assert((v+k*w)*(m*p) == v*(m*p)+(k*w)*(m*p)) by(nonlinear_arith);
    assert(v*(m*p) == (v*m)*p) by(nonlinear_arith);
    assert((k*w)*(m*p) == (k*p)*(w*m)) by(nonlinear_arith);
    assert((top+k*p)*total == top*total+(k*p)*total) by(nonlinear_arith);
    remainder_of(value(a,N as int)*(m*p),z,top+k*p,total);
}
}

verus! {
/// Limbs from start on, as an integer.
pub open spec fn run<const N: usize>(lo: [u64; N], hi: [u64; N], start: int, n: int) -> int decreases n {
    if n <= 0 { 0 } else { run(lo,hi,start,n-1)+limb(lo,hi,start+n-1)*weight(n-1) }
}

proof fn run_joins<const N: usize>(lo: [u64; N], hi: [u64; N], start: int, n: int, m: int)
    requires 0 <= n, 0 <= m,
    ensures run(lo,hi,start,n+m) == run(lo,hi,start,n)+run(lo,hi,start+n,m)*weight(n),
    decreases m,
{
    if m > 0 {
        run_joins(lo,hi,start,n,m-1);
        weights(n,m-1);
        let (r,x,w,v) = (run(lo,hi,start+n,m-1),limb(lo,hi,start+n+m-1),weight(m-1),weight(n));
        assert((r+x*w)*v == r*v+x*(v*w)) by(nonlinear_arith);
    } else {
        assert(0*weight(n) == 0);
    }
}

proof fn run_low<const N: usize>(lo: [u64; N], hi: [u64; N], n: int)
    requires 0 <= n <= N,
    ensures run(lo,hi,0,n) == value(lo,n),
    decreases n,
{ if n > 0 { run_low(lo,hi,n-1); } }

proof fn run_high<const N: usize>(lo: [u64; N], hi: [u64; N], n: int)
    requires 0 <= n <= N,
    ensures run(lo,hi,N as int,n) == value(hi,n),
    decreases n,
{ if n > 0 { run_high(lo,hi,n-1); } }

proof fn run_bounds<const N: usize>(lo: [u64; N], hi: [u64; N], start: int, n: int)
    requires 0 <= start, 0 <= n,
    ensures 0 <= run(lo,hi,start,n) < weight(n),
    decreases n,
{
    if n > 0 {
        run_bounds(lo,hi,start,n-1);
        let (r,x,w) = (run(lo,hi,start,n-1),limb(lo,hi,start+n-1),weight(n-1));
        assert(0 <= x <= base()-1);
        assert(0 <= r+x*w < w*base()) by(nonlinear_arith) requires 0 <= r < w, 0 <= x <= base()-1;
    }
}

/// One limb of a right shift.
pub proof fn fused_right(a: u64, b: u64, s: u32)
    requires s < 64,
    ensures ((a >> s) | ((b << 1) << ((63-s) as u32)))*two(s as int)+a as int%two(s as int)
        == a+(b as int%two(s as int))*base(),
{
    let (p,q) = (two(s as int),two(64-s)); let t = (63-s) as u32;
    halves_of_base(s as int); halves_of_base(64-s);
    let u = (b as u128) << 64 | a as u128;
    assert((u >> s) as u64 == (a >> s) | ((b << 1) << t)) by(bit_vector)
        requires s < 64, t == sub(63,s), u == (b as u128) << 64 | a as u128;
    crate::limb_steps::join(b,a);
    lemma_u128_shr_is_div(u,s as u128);
    halves(u >> s);
    lemma_fundamental_div_mod(a as int,p);
    lemma_fundamental_div_mod(b as int,p);
    let (a1,a0,b1,b0) = (a as int/p,a as int%p,b as int/p,b as int%p);
    assert(b*base()+a == (b*q+a1)*p+a0) by(nonlinear_arith) requires a == p*a1+a0, p*q == base();
    lemma_fundamental_div_mod_converse(b*base()+a,p,b*q+a1,a0);
    assert(0 <= a1 < q) by(nonlinear_arith) requires a == p*a1+a0, 0 <= a0 < p, 0 <= a < base(), p*q == base();
    assert(b*q+a1 == b1*base()+(b0*q+a1)) by(nonlinear_arith) requires b == p*b1+b0, p*q == base();
    assert(0 <= b0*q+a1 < base()) by(nonlinear_arith) requires 0 <= b0 <= p-1, 0 <= a1 < q, p*q == base();
    lemma_fundamental_div_mod_converse(b*q+a1,base(),b1,b0*q+a1);
    assert((b0*q+a1)*p+a0 == a+b0*base()) by(nonlinear_arith) requires a == p*a1+a0, p*q == base();
}

pub proof fn right_step(z: int, p: int, y: int, r: int, from: int, to: int, x: int, w: int, total: int)
    requires z*p+r == total+from*w, y*p+from == x+to*base(),
    ensures (z+y*w)*p+r == total+x*w+to*(w*base()),
{
    assert((z+y*w)*p == z*p+(y*p)*w) by(nonlinear_arith);
    assert((y*p+from)*w == (x+to*base())*w);
    assert((y*p+from)*w == (y*p)*w+from*w) by(nonlinear_arith);
    assert((x+to*base())*w == x*w+to*(w*base())) by(nonlinear_arith);
}

/// The shifted limbs are the quotient by 2^shift modulo the weight.
pub proof fn right_total<const N: usize>(lo: [u64; N], hi: [u64; N], z: int, skip: int, s: int)
    requires 0 <= skip < N, 0 <= s < 64, 0 <= z < weight(N as int),
        z*two(s)+limb(lo,hi,skip)%two(s)
            == run(lo,hi,skip,N as int)+(limb(lo,hi,skip+N)%two(s))*weight(N as int),
    ensures z == (whole(lo,hi)/two(64*skip+s))%weight(N as int),
{
    let (p,w,m) = (two(s),weight(N as int),weight(skip));
    halves_of_base(s);
    run_low(lo,hi,N as int); run_high(lo,hi,N as int);
    run_joins(lo,hi,0,N as int,N as int);
    run_joins(lo,hi,0,skip,2*N-skip);
    run_joins(lo,hi,skip,N as int,N-skip);
    run_bounds(lo,hi,0,skip);
    positive(skip);
    let (x,y,r) = (run(lo,hi,skip,2*N-skip),run(lo,hi,skip+N,N-skip),limb(lo,hi,skip)%p);
    // Later limbs are multiples of 2^s.
    run_joins(lo,hi,skip+N,1,N-skip-1);
    reveal_with_fuel(run,2); reveal_with_fuel(weight,2);
    let (y0,more) = (limb(lo,hi,skip+N),run(lo,hi,skip+N+1,N-skip-1));
    assert(y == y0+more*base());
    assert(y == y0+(more*two(64-s))*p) by(nonlinear_arith) requires y == y0+more*base(), p*two(64-s) == base();
    lemma_mod_multiples_vanish(more*two(64-s),y0,p);
    assert(p*(more*two(64-s)) == (more*two(64-s))*p) by(nonlinear_arith);
    lemma_fundamental_div_mod(y,p);
    let k = y/p;
    assert(x == (z+k*w)*p+r) by(nonlinear_arith)
        requires x == run(lo,hi,skip,N as int)+y*w, y == p*k+y%p, z*p+r == run(lo,hi,skip,N as int)+(y%p)*w;
    lemma_fundamental_div_mod_converse(x,p,z+k*w,r);
    let first = run(lo,hi,0,skip);
    assert(whole(lo,hi) == x*m+first);
    lemma_fundamental_div_mod_converse(whole(lo,hi),m,x,first);
    weight_two(skip);
    lemma_pow2_adds((64*skip) as nat,s as nat);
    bounded(lo,N as int); bounded(hi,N as int);
    assert(whole(lo,hi) >= 0) by(nonlinear_arith)
        requires whole(lo,hi) == value(lo,N as int)+value(hi,N as int)*w, value(lo,N as int) >= 0, value(hi,N as int) >= 0, w >= 0;
    lemma_div_denominator(whole(lo,hi),m,p);
    remainder_of(z+k*w,z,k,w);
}

/// Two limbs from a right shift of four.
pub proof fn right_pair(l: u128, h: u128, s: u32)
    requires s < 128,
    ensures (l >> s | (h << 1) << ((127-s) as u32))
        == ((l+h*(base()*base()))/two(s as int))%(base()*base()),
{
    let (p,q,m) = (two(s as int),two(128-s),base()*base()); let t = (127-s) as u32;
    shifted_pair(l,s);
    lemma_u128_shr_is_div(l,s as u128);
    let y = (h << 1) << t;
    assert(y == (h*q)%m) by {
        if s == 0 {
            assert(y == 0) by(bit_vector) requires s == 0, t == sub(127,s), y == (h << 1) << t;
            lemma2_to64();
            assert(q == m) by(nonlinear_arith) requires p*q == m, p == 1;
            vstd::arithmetic::div_mod::lemma_mod_multiples_basic(h as int,m);
        } else {
            let c = (128-s) as u32;
            assert(y == h << c) by(bit_vector) requires 0 < s < 128, t == sub(127,s), c == sub(128,s), y == (h << 1) << t;
            shifted_pair(h,c);
        }
    }
    assert(l >> s | y == (l >> s)+y) by(bit_vector) requires s < 128, t == sub(127,s), y == (h << 1) << t;
    let (l1,l0) = (l as int/p,l as int%p);
    lemma_fundamental_div_mod(l as int,p);
    assert(l+h*m == (h*q+l1)*p+l0) by(nonlinear_arith) requires l == p*l1+l0, p*q == m;
    lemma_fundamental_div_mod_converse(l+h*m,p,h*q+l1,l0);
    assert(0 <= l1 < q) by(nonlinear_arith) requires l == p*l1+l0, 0 <= l0 < p, 0 <= l < m, p*q == m;
    assert(p*q == q*p) by(nonlinear_arith);
    aligned(h as int,l1,q,p);
}
}

verus! {
pub proof fn either(x: u64, y: u64)
    ensures (x | y == 0) == (x == 0 && y == 0),
{ assert((x | y == 0) == (x == 0 && y == 0)) by(bit_vector); }

pub proof fn two_weight()
    ensures weight(2) == base()*base(), weight(1) == base(), weight(0) == 1,
{ reveal_with_fuel(weight,3); }

pub proof fn two_limbs<const N: usize>(a: [u64; N])
    requires N >= 2,
    ensures value(a,2) == a[1]*base()+a[0], value(a,2) < base()*base(),
{ reveal_with_fuel(value,3); two_weight(); bounded(a,2); }

/// The highest nonzero limb determines the bit length.
pub proof fn leading_bit<const N: usize>(a: [u64; N], i: int)
    requires 0 <= i < N, a[i] != 0, forall|k: int| i < k < N ==> a[k] == 0,
    ensures ({ let z = 64*i+64-u64_leading_zeros(a[i]);
        64*i < z <= 64*i+64 && two(z-1) <= value(a,N as int) < two(z) && value(a,N as int) != 0 }),
{
    let x = a[i];
    axiom_u64_leading_zeros(x);
    let c = u64_leading_zeros(x);
    let n = 64-c;
    leading_word(x);
    zeros(a,i+1,N as int);
    bounded(a,i);
    weight_two(i);
    lemma_pow2_adds((64*i) as nat,n as nat);
    lemma_pow2_adds((64*i) as nat,(n-1) as nat);
    let (w,v) = (weight(i),value(a,i));
    assert(w*two(n-1) <= v+x*w < w*two(n)) by(nonlinear_arith)
        requires two(n-1) <= x <= two(n)-1, 0 <= v < w;
    lemma_pow2_pos((64*i+n-1) as nat);
}

pub proof fn leading_word(x: u64)
    requires x != 0,
    ensures ({ let n = 64-u64_leading_zeros(x); 1 <= n <= 64 && two(n-1) <= x < two(n) }),
{
    axiom_u64_leading_zeros(x);
    let c = u64_leading_zeros(x);
    let n = 64-c;
    halves_of_base(n); halves_of_base(n-1);
    lemma_u64_shr_is_div(x,(n-1) as u64);
    lemma_fundamental_div_mod(x as int,two(n-1));
    let k = (n-1) as u64;
    assert(sub(63u64,c as u64) == k);
    assert((x >> k) & 1 != 0 ==> x >> k >= 1) by(bit_vector);
    let (y,p) = (x as int/two(n-1),two(n-1));
    assert(x >= p) by(nonlinear_arith) requires x == p*y+x as int%p, y >= 1, x as int%p >= 0, p >= 1;
    if n < 64 {
        lemma_u64_shr_is_div(x,n as u64);
        assert(sub(64u64,c as u64) == n as u64);
        lemma_fundamental_div_mod(x as int,two(n));
        assert(two(n)*(x as int/two(n)) == 0) by(nonlinear_arith) requires x as int/two(n) == 0;
    }
}
}

use vstd::arithmetic::power::{lemma_pow_increases, lemma_pow0, pow};

verus! {
// The verifier's library does not specify this.
pub assume_specification [u32::div_ceil] (x: u32, y: u32) -> (z: u32)
    requires y == 64,
    ensures z == (x+63)/64;

/// The quotient, and the remainder and divisor in units of 2^-shift.
pub open spec fn divided(m: int, d: int, q: int, r: int, scaled: int, shift: int) -> bool {
    d > 0 && q == m/d && r == (m%d)*two(shift) && scaled == d*two(shift)
}

/// Read the result off the identity of the long division.
pub proof fn unscaled(m: int, d: int, q: int, r: int, p: int)
    requires m*p == q*(d*p)+r, 0 <= r < d*p, p >= 1, d >= 1,
    ensures q == m/d, r == (m%d)*p,
{
    let x = m-q*d;
    assert(r == x*p) by(nonlinear_arith) requires m*p == q*(d*p)+r, x == m-q*d;
    assert(0 <= x < d) by(nonlinear_arith) requires 0 <= x*p < d*p, p >= 1;
    lemma_fundamental_div_mod_converse(m,d,q,x);
}

/// Bring down one limb and divide.
pub proof fn loop_step(total: int, q: int, d: int, rem: int, next: int, low: int, x: int, r: int, w: int)
    requires total == q*d+rem*(w*base())+(low+next*w), rem*base()+next == x*d+r,
    ensures total == (q+x*w)*d+r*w+low,
{
    assert((rem*base()+next)*w == (x*d+r)*w);
    assert((rem*base()+next)*w == rem*(w*base())+next*w) by(nonlinear_arith);
    assert((x*d+r)*w == (x*w)*d+r*w) by(nonlinear_arith);
    assert((q+x*w)*d == q*d+(x*w)*d) by(nonlinear_arith);
}

/// Nothing is left to bring down after the last step.
pub proof fn loop_end(total: int, m: int, q: int, d: int, scaled: int, r: int, w: int, low: int, p: int)
    requires total == q*scaled+r*w+low, w == 1, low == 0, scaled == d*p, total == m*p,
        0 <= r < scaled, p >= 1, d >= 1,
    ensures q == m/d, r == (m%d)*p,
{
    assert(r*w == r) by(nonlinear_arith) requires w == 1;
    assert(q*scaled == q*(d*p));
    unscaled(m,d,q,r,p);
}

/// A small value only uses its low limbs.
pub proof fn short<const N: usize>(a: [u64; N], len: int, n: int)
    requires 0 <= len <= n <= N, value(a,n) < weight(len),
    ensures forall|i: int| len <= i < n ==> a[i] == 0, value(a,len) == value(a,n),
    decreases n-len,
{
    if n > len {
        bounded(a,n-1);
        let (v,x,w) = (value(a,n-1),a[n-1] as int,weight(n-1));
        weights(len,n-1-len);
        positive(len); positive(n-1-len);
        assert(w >= weight(len)) by(nonlinear_arith) requires w == weight(len)*weight(n-1-len), weight(len) >= 1, weight(n-1-len) >= 1;
        assert(x == 0) by(nonlinear_arith) requires v+x*w < w, v >= 0, x >= 0, w >= 1;
        assert(x*w == 0) by(nonlinear_arith) requires x == 0;
        short(a,len,n-1);
    }
}

/// A divisor shifted by its leading zeros has its top bit set.
pub proof fn normalized(d: int, n: int, s: int)
    requires 1 <= n, 0 <= s, two(n-1) <= d < two(n),
    ensures two(n+s-1) <= d*two(s) < two(n+s), 2*two(n+s-1) == two(n+s), two(s) >= 1,
{
    lemma_pow2_adds((n-1) as nat,s as nat);
    lemma_pow2_adds(n as nat,s as nat);
    lemma_pow2_adds((n+s-1) as nat,1);
    lemma2_to64();
    lemma_pow2_pos(s as nat);
    assert(two(n-1)*two(s) <= d*two(s) && d*two(s) < two(n)*two(s)) by(nonlinear_arith)
        requires two(n-1) <= d < two(n), two(s) >= 1;
}

pub proof fn shifted_word(d: u64, s: u32)
    requires s < 64, d*two(s as int) < base(),
    ensures d << s == d*two(s as int),
{ lemma_u64_shr_is_div(0,0); vstd::bits::lemma_u64_shl_is_mul(d,s as u64); }

pub proof fn shifted_two(d: u128, s: u32)
    requires s < 128, d*two(s as int) < base()*base(),
    ensures d << s == d*two(s as int),
{ lemma_u128_shl_is_mul(d,s as u128); }

/// A proper high part leaves room for the bits shifted into it.
pub proof fn room(h: int, d: int, p: int, x: int, m: int)
    requires 0 <= h < d, p >= 1, 0 <= x < p, d*p < m,
    ensures 0 <= h*p+x < d*p, (h*p)/m == 0,
{
    assert(0 <= h*p <= d*p-p) by(nonlinear_arith) requires 0 <= h <= d-1, p >= 1;
    lemma_fundamental_div_mod_converse(h*p,m,0,h*p);
}

/// Join the two shifted halves.
pub proof fn joined(lo: int, hi: int, p: int, x: int, low: int, w: int)
    requires low+x*w == lo*p,
    ensures (lo+hi*w)*p == (hi*p+x)*w+low,
{ assert((lo+hi*w)*p == (hi*p+x)*w+low) by(nonlinear_arith) requires low+x*w == lo*p; }

/// Bits from two limbs shifted into a pair.
pub proof fn fused_pair(h: u128, c: u128, s: u32)
    requires s < 128, h*two(s as int) < base()*base(),
    ensures (h << s | (c >> 1) >> ((127-s) as u32)) == h*two(s as int)+(c*two(s as int))/(base()*base()),
        0 <= (c*two(s as int))/(base()*base()) < two(s as int),
{
    let (p,q,m) = (two(s as int),two(128-s),base()*base()); let t = (127-s) as u32;
    shifted_two(h,s);
    shifted_pair(c,s);
    let y = (c >> 1) >> t;
    let (c1,c0) = (c as int/q,c as int%q);
    lemma_fundamental_div_mod(c as int,q);
    aligned(c as int,0,p,q);
    assert(y == c1) by {
        if s == 0 {
            assert(y == 0) by(bit_vector) requires s == 0, t == sub(127,s), y == (c >> 1) >> t;
            lemma2_to64();
            assert(q == m) by(nonlinear_arith) requires p*q == m, p == 1;
            lemma_fundamental_div_mod_converse(c as int,q,0,c as int);
        } else {
            let k = (128-s) as u32;
            assert(y == c >> k) by(bit_vector) requires 0 < s < 128, t == sub(127,s), k == sub(128,s), y == (c >> 1) >> t;
            lemma_u128_shr_is_div(c,k as u128);
        }
    }
    assert(h << s | y == (h << s)+y) by(bit_vector) requires s < 128, t == sub(127,s), y == (c >> 1) >> t;
    assert(0 <= c1 < p) by(nonlinear_arith) requires c == q*c1+c0, 0 <= c0 < q, 0 <= c < m, p*q == m;
}

/// The top two limbs determine the bits shifted out of the low half.
pub proof fn shifted_out<const N: usize>(lo: [u64; N], s: int, low: int)
    requires 2 <= N, 0 <= s < 128, low == (value(lo,N as int)*two(s))%weight(N as int),
    ensures low+(((lo[N-1]*base()+lo[N-2])*two(s))/(base()*base()))*weight(N as int) == value(lo,N as int)*two(s),
{
    crate::limb_steps::leading(lo,N as int);
    bounded(lo,N-2);
    shifted_pair(0,s as u32);
    let (c,r,w,p,m) = (lo[N-1]*base()+lo[N-2],value(lo,N-2),weight(N-2),two(s),base()*base());
    let k = (c*p)/m;
    lemma_fundamental_div_mod(c*p,m);
    aligned(c,0,p,two(128-s));
    let t = (c*p)%m;
    assert((r+c*w)*p == k*(m*w)+(t*w+r*p)) by(nonlinear_arith) requires c*p == m*k+t;
    assert(0 <= t*w+r*p < m*w) by(nonlinear_arith) requires 0 <= t <= m-p, 0 <= r < w, p >= 1;
    lemma_fundamental_div_mod_converse((r+c*w)*p,m*w,k,t*w+r*p);
}

/// The two shifts of a full division split the shifted dividend.
pub proof fn split_dividend(lo: int, hi: int, d: int, p: int, q: int, w: int)
    requires 0 <= lo < w, 0 <= hi < d, p*q == w, p >= 1, q >= 1, d*p < w,
    ensures ({ let m = lo+hi*w;
        m*p == (m/q)*w+(lo*p)%w && 0 <= m/q < d*p && (m/q)%w == m/q }),
{
    let m = lo+hi*w; let (x,r) = (m/q,m%q);
    lemma_fundamental_div_mod(m,q);
    assert(0 <= hi*w <= d*w-w) by(nonlinear_arith) requires 0 <= hi <= d-1, w >= 1;
    assert(m*p == x*w+r*p) by(nonlinear_arith) requires m == q*x+r, p*q == w;
    assert(0 <= r*p < w) by(nonlinear_arith) requires 0 <= r <= q-1, p*q == w, p >= 1;
    assert(lo*p == (x-hi*p)*w+r*p) by(nonlinear_arith) requires m*p == x*w+r*p, m == lo+hi*w;
    lemma_fundamental_div_mod_converse(lo*p,w,x-hi*p,r*p);
    assert(x >= 0) by(nonlinear_arith) requires m == q*x+r, r < q, m >= 0, q >= 1;
    assert(x < d*p) by(nonlinear_arith) requires m == q*x+r, r >= 0, m < d*w, p*q == w, q >= 1;
    lemma_fundamental_div_mod_converse(x,w,0,x);
}

/// A value of at least half the weight has its top bit set.
pub proof fn top_limb<const N: usize>(a: [u64; N], n: int)
    requires 1 <= n <= N, 2*value(a,n) >= weight(n),
    ensures a[n-1] >= 9223372036854775808,
{
    bounded(a,n-1);
    let (v,x,w) = (value(a,n-1),a[n-1] as int,weight(n-1));
    assert(2*x+2 > base()) by(nonlinear_arith) requires 2*(v+x*w) >= w*base(), v < w, w >= 1;
}

/// What a prepared power of ten contains.
pub open spec fn prepared<const N: usize>(power: [u64; N], scaled: [u64; N], shift: u32, v: u64, len: usize) -> bool {
    1 <= len <= N && shift < 64 && scaled[len-1] >= 9223372036854775808
    && (forall|i: int| len <= i < N ==> scaled[i] == 0)
    && value(scaled,N as int) == value(power,N as int)*two(shift as int)
    && (len == 1 ==> inverts(scaled[0] as int,v as int,base()*base()))
    && (len > 1 ==> inverts(scaled[len-1]*base()+scaled[len-2],v as int,base()*base()*base()))
}

/// The dividend of a prepared power, shifted within its limbs.
pub proof fn prepared_start<const N: usize>(lo: [u64; N], hi: [u64; N], power: [u64; N], scaled: [u64; N],
    low: [u64; N], rem: [u64; N], s: int, len: int)
    requires 1 <= len <= N, 0 <= s < 64, value(hi,N as int) < value(power,N as int),
        value(scaled,N as int) == value(power,N as int)*two(s),
        forall|i: int| len <= i < N ==> scaled[i] == 0,
        value(low,N as int)+above(lo[N-1] as int,s)*weight(N as int) == value(lo,N as int)*two(s)+above(0,s),
        value(rem,N as int)+above(hi[N-1] as int,s)*weight(N as int)
            == value(hi,N as int)*two(s)+above(lo[N-1] as int,s),
    ensures whole(lo,hi)*two(s) == value(rem,N as int)*weight(N as int)+value(low,N as int),
        value(rem,len) == value(rem,N as int), value(scaled,len) == value(scaled,N as int),
        value(rem,len) < value(scaled,len), forall|i: int| len <= i < N ==> rem[i] == 0,
{
    let (n,w,p) = (N as int,weight(N as int),two(s));
    halves_of_base(s);
    bounded(hi,n); bounded(rem,n); bounded(scaled,n); bounded(scaled,len);
    zeros(scaled,len,n);
    fused(lo[N-1],0,s as u32);
    let (x,y) = (above(lo[N-1] as int,s),above(hi[N-1] as int,s));
    fused(0,lo[N-1],s as u32);
    fused(0,hi[N-1],s as u32);
    assert(above(0,s) == 0);
    room(value(hi,n),value(power,n),p,x,w);
    assert(y == 0) by(nonlinear_arith) requires value(rem,n)+y*w < w, value(rem,n) >= 0, y >= 0, w >= 1;
    assert(y*w == 0) by(nonlinear_arith) requires y == 0;
    joined(value(lo,n),value(hi,n),p,x,value(low,n),w);
    short(rem,len,n);
}
}

verus! {
pub proof fn word_quotient(n: int, hi: int, lo: int, d: int)
    requires n == hi*base()+lo, 0 <= hi < d, 0 <= lo < base(), d < base(),
    ensures 0 <= n/d < base(), ({ let x = lo-((n/d)*d)%base(); n%d == if x < 0 { x+base() } else { x } }),
{
    let (q,r,b) = (n/d,n%d,base());
    lemma_fundamental_div_mod(n,d);
    assert(q*d == d*q) by(nonlinear_arith);
    crate::limb_steps::small_quotient(hi,lo,d,q,r,b);
    let j = crate::limb_steps::low_residual(lo,q,d,b);
    let x = lo-(q*d)%b;
    let c = if x < 0 { 1int } else { 0int };
    assert(x+c*b == r+(j+c-hi)*b) by(nonlinear_arith) requires x == lo-(q*d-j*b), hi*b+lo == q*d+r;
    crate::limb_steps::wrapped(r,x+c*b,j+c-hi,b);
}

/// Fewer than 129 bits fit two limbs.
pub proof fn two_more<const N: usize>(d: int, a: [u64; N])
    ensures forall|n: int| 0 <= n <= 128 && d < #[trigger] two(n) ==> d < base()*base(),
{
    assert forall|n: int| 0 <= n <= 128 && d < #[trigger] two(n) implies d < base()*base() by {
        weight_two(2); two_weight();
        if n < 128 { lemma_pow2_strictly_increases(n as nat,128); }
    }
}

pub proof fn split_weight(n: int, s: int)
    requires 0 <= s <= n,
    ensures two(s)*two(n-s) == two(n), two(s) >= 1, two(n-s) >= 1,
{ lemma_pow2_adds(s as nat,(n-s) as nat); lemma_pow2_pos(s as nat); lemma_pow2_pos((n-s) as nat); }

pub proof fn small(x: int, m: int)
    requires 0 <= x < m,
    ensures x%m == x,
{ lemma_fundamental_div_mod_converse(x,m,0,x); }

pub proof fn unshifted(lo: int, hi: int, w: int, q: int)
    requires 0 <= lo < w, q == w,
    ensures (lo+hi*w)/q == hi,
{ lemma_fundamental_div_mod_converse(lo+hi*w,w,hi,lo); }

pub proof fn short_pair(rem: u128, next: u64)
    ensures rem as int/base() == 0 ==> (rem << 64 | next as u128) == rem*base()+next,
{
    if rem as int/base() == 0 {
        lemma_fundamental_div_mod(rem as int,base());
        let x = rem as u64;
        assert(rem == x as u128);
        crate::limb_steps::join(x,next);
    }
}

pub proof fn leading_pair(x: u128)
    requires x != 0,
    ensures ({ let n = 128-u128_leading_zeros(x); 1 <= n <= 128 && two(n-1) <= x < two(n) }),
{
    axiom_u128_leading_zeros(x);
    let c = u128_leading_zeros(x);
    let n = 128-c; let k = (n-1) as u128;
    lemma_pow2_pos((n-1) as nat);
    lemma_u128_shr_is_div(x,k);
    assert(sub(127u128,c as u128) == k);
    assert((x >> k) & 1 != 0 ==> x >> k >= 1) by(bit_vector);
    lemma_fundamental_div_mod(x as int,two(n-1));
    let (y,p) = (x as int/two(n-1),two(n-1));
    assert(x >= p) by(nonlinear_arith) requires x == p*y+x as int%p, y >= 1, x as int%p >= 0, p >= 1;
    if n < 128 {
        lemma_pow2_pos(n as nat);
        lemma_u128_shr_is_div(x,n as u128);
        assert(sub(128u128,c as u128) == n as u128);
        lemma_fundamental_div_mod(x as int,two(n));
        assert(x as int/two(n) == 0);
        assert(two(n)*(x as int/two(n)) == 0) by(nonlinear_arith) requires x as int/two(n) == 0;
    } else {
        weight_two(2); two_weight();
    }
}
}

verus! {
/// Successive powers of ten, up to the k-th.
pub proof fn ten(i: nat, k: nat)
    requires i <= k,
    ensures pow(10,0) == 1, pow(10,i+1) == 10*pow(10,i), i < k ==> pow(10,i+1) <= pow(10,k), pow(10,i) >= 1,
{
    lemma_pow0(10);
    vstd::arithmetic::power::lemma_pow_positive(10,i);
    vstd::arithmetic::power::lemma_pow_adds(10,1,i);
    vstd::arithmetic::power::lemma_pow1(10);
    if i < k { lemma_pow_increases(10,i+1,k); }
}

pub proof fn carried(x: int, c: int, w: int)
    requires x >= 0, c >= 1, w >= 0,
    ensures x+c*w >= w,
{ assert(x+c*w >= w) by(nonlinear_arith) requires x >= 0, c >= 1, w >= 0; }

/// Shifting a power until its last limb is full.
pub proof fn prepare<const N: usize>(power: [u64; N], scaled: [u64; N], n: int, len: int, s: int)
    requires 1 <= n <= 64*N, len == (n+63)/64, s == 64*len-n, two(n-1) <= value(power,N as int) < two(n),
        value(scaled,N as int)+above(power[N-1] as int,s)*weight(N as int)
            == value(power,N as int)*two(s)+above(0,s),
    ensures 1 <= len <= N, 0 <= s < 64, value(scaled,N as int) == value(power,N as int)*two(s),
        forall|i: int| len <= i < N ==> scaled[i] == 0, scaled[len-1] >= 9223372036854775808,
{
    let w = weight(N as int);
    normalized(value(power,N as int),n,s);
    weight_two(len); weight_two(N as int);
    if len < N { lemma_pow2_strictly_increases((64*len) as nat,(64*N) as nat); }
    fused(power[N-1],0,s as u32);
    fused(0,0,s as u32);
    assert(above(0,s) == 0);
    bounded(scaled,N as int);
    let y = above(power[N-1] as int,s);
    assert(y == 0) by(nonlinear_arith) requires value(scaled,N as int)+y*w < w, value(scaled,N as int) >= 0, y >= 0, w >= 1;
    assert(y*w == 0) by(nonlinear_arith) requires y == 0;
    short(scaled,len,N as int);
    top_limb(scaled,len);
}

/// The inverse of (d, 0) is that of d, and the high word is proper.
pub proof fn even_pair(h1: int, h0: int, d: int, v: int)
    requires inverts(d*base()+0,v,base()*base()*base()), h1*base()+h0 < d*base(), 0 <= h0,
    ensures inverts(d,v,base()*base()), h1 < d,
{
    let b = base();
    assert((v+b)*(d*b) == ((v+b)*d)*b) by(nonlinear_arith);
    assert((v+b+1)*(d*b) == ((v+b+1)*d)*b) by(nonlinear_arith);
}

/// Two one-word steps divide by (d, 0) and keep the last word.
pub proof fn two_steps(high: int, low: int, h1: int, h0: int, l1: int, l0: int, d: int, q1: int, r1: int, q0: int, r0: int)
    requires high == h1*base()+h0, low == l1*base()+l0, h1*base()+h0 == q1*d+r1, r1*base()+l1 == q0*d+r0,
        0 <= r0 < d, 0 <= l0 < base(),
    ensures high*(base()*base())+low == (q1*base()+q0)*(d*base())+(r0*base()+l0),
        0 <= r0*base()+l0 < d*base(),
{
    let b = base();
    assert((q1*d+r1)*b+l1 == (q1*b+q0)*d+r0) by(nonlinear_arith) requires r1*b+l1 == q0*d+r0;
    let q = q1*b+q0;
    assert(q*(d*b) == (q*d)*b) by(nonlinear_arith);
    assert(high*b+l1 == q*d+r0);
    assert((high*b+l1)*b == high*(b*b)+l1*b) by(nonlinear_arith);
    assert((q*d+r0)*b == (q*d)*b+r0*b) by(nonlinear_arith);
}

/// One word of dividend above and one below, without a shift.
pub proof fn native_result<const N: usize>(lo: [u64; N], hi: [u64; N], d: int, q: int, r: int)
    requires N == 1, q == (hi[0]*base()+lo[0])/d, r == (hi[0]*base()+lo[0])%d, d > 0,
    ensures divided(whole(lo,hi),d,q,r,d,0),
{
    crate::limb_steps::single(lo); crate::limb_steps::single(hi);
    two_weight(); halves_of_base(0);
    assert(r*1 == r && d*1 == d);
}
}
