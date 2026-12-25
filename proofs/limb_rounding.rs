//! Proofs for the final rounding on limbs.
use core::cmp::Ordering;

use vstd::{
    arithmetic::{
        div_mod::{lemma_fundamental_div_mod, lemma_fundamental_div_mod_converse},
        power::{lemma_pow_adds, lemma_pow_increases, lemma_pow_positive, lemma_pow0, lemma_pow1, pow},
    },
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecBitOr, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecNeg, SpecOrd, SpecShl, SpecSub, View,
        int, nat, verus,
    },
    slice::SliceAdditionalSpecFns,
};

use crate::{
    Rounding,
    contract::{flags, increment, to_infinity},
    finish::steps::Rounded,
    kernel::Layout,
    limbs::{Far, Reciprocal},
    limb_cuts::{complete, covers_far, covers_near, longest, pair_below, sound, sound_far, sound_near, tens},
    limb_loops::{two, two_limbs, whole},
    limb_steps::{base, bit, bounded, positive, single, value, weight, zeros},
    limb_sums::{joins, lighter, shared, tight},
};

verus! {
/// 10^k.
pub open spec fn ten(k: int) -> int { pow(10,k as nat) }

/// The tables of a layout divide by every power of ten from 10 to the
/// largest cut, for quotients below 10^p, where p is the largest precision
/// that shares them.
pub(crate) open spec fn tables<C: Layout<M>, const M: usize>() -> bool {
    let p = C::CUT@.len()-3;
    &&& 1 <= M <= 4 && 16 <= p && 1 <= C::P <= p && 1 <= C::FIRST <= p && C::FIRST+C::FAR@.len() == 2*p
    &&& complete(M as int,C::TEN@.len() as int) && 2*p <= C::TEN@.len() <= 2*p+15 && C::TEN@.len() <= 155 && tens(C::TEN@)
    &&& forall|k: int| 1 <= k < C::CUT@.len() ==> sound_near(#[trigger] C::CUT@[k],k,p)
    &&& forall|k: int| 0 <= k < C::FAR@.len() ==> sound_far(#[trigger] C::FAR@[k],C::FIRST+k,p)
}

/// The parameters that describe the format of a layout.
pub(crate) open spec fn shape<T: Layout<N>, const N: usize>() -> bool {
    &&& tables::<T,N>() && T::P <= T::EMAX <= 2097152
    &&& T::LOW == 2-T::EMAX-T::P && T::HIGH == T::EMAX+1-T::P && T::NORMAL == 1-T::EMAX
    &&& value(T::LIMIT,N as int) == ten(T::P as int) && value(T::DECADE,N as int) == ten(T::P-1)
}

/// Number of decimal digits.
pub open spec fn count(m: int) -> int decreases m { if m <= 0 { 0 } else { 1+count(m/10) } }

/// Digits to drop for a precision of p and no exponent below Etiny.
pub open spec fn dropped(p: int, emax: int, len: int, e: int) -> int {
    let excess = if len > p { len-p } else { 0 };
    if e+excess < 2-emax-p { 2-emax-p-e } else { excess }
}

/// The discarded part against half a unit. The tail only breaks a tie.
pub open spec fn side(rest: int, d: int, tail: bool) -> Ordering {
    if 2*rest < d { Ordering::Less } else if 2*rest == d && !tail { Ordering::Equal } else { Ordering::Greater }
}

/// The numbers that the final rounding accepts.
pub open spec fn input(p: int, emax: int, m: int, e: int, tail: bool) -> bool {
    if m == 0 { !tail } else {
        i64::MIN+p <= e <= i64::MAX-155 && (tail ==> dropped(p,emax,count(m),e) > 0)
    }
}

/// A result as unbounded integers.
pub struct Seen { pub neg: bool, pub infinite: bool, pub coeff: int, pub e: int }
pub(crate) open spec fn seen<const N: usize>(z: Rounded<N>) -> Seen {
    Seen { neg: z.neg, infinite: z.infinite, coeff: value(z.coeff,N as int), e: z.e as int }
}

/// The number m 10^e, with a tail below its last unit, rounded once to p
/// digits and to exponents up to emax. All conditions are in the status.
#[verifier::opaque]
pub(crate) open spec fn outcome(p: int, emax: int, neg: bool, m: int, e: int, tail: bool, r: Rounding, z: Seen, status: u16) -> bool {
    let (low,high,limit) = (2-emax-p,emax+1-p,ten(p));
    z.neg == neg && if m == 0 {
        !z.infinite && z.coeff == 0 && z.e == (if e < low { low } else if e > high { high } else { e })
        && status == flags(e < low || e > high,false,false,false,false)
    } else {
        let len = count(m);
        let n = dropped(p,emax,len,e);
        let (q,rest) = (m/ten(n),m%ten(n));
        let lost = rest != 0 || tail;
        let raw = q+bit(lost && increment(r,neg,q,side(rest,ten(n),tail)));
        let carry = raw == limit;
        let c = if carry { ten(p-1) } else { raw };
        let x = e+n+bit(carry);
        let coeff = if x > high { c*ten(x-high) } else { c };
        let overflow = coeff >= limit;
        // The leading digit is below the least normal number.
        let tiny = e+len-1 < 1-emax;
        status == flags(!overflow && (x > high || raw == 0),n > 0,lost,tiny,overflow) && if overflow {
            if to_infinity(r,neg) { z.infinite && z.coeff == 0 && z.e == 0 }
            else { !z.infinite && z.coeff == limit-1 && z.e == high }
        } else {
            !z.infinite && z.coeff == coeff && 0 <= coeff < limit && z.e == (if x > high { high } else { x })
            && low <= z.e <= high
        }
    }
}
}

verus! {
pub proof fn few_limbs<const N: usize>(z: [u64; N], x: u128)
    requires N > 0, z[0] == x as int%base(), N > 1 ==> z[1] == x as int/base(), N == 1 ==> x < base(),
        forall|k: int| 2 <= k < N ==> z[k] == 0,
    ensures value(z,N as int) == x,
{
    single(z); lemma_fundamental_div_mod(x as int,base());
    if N > 1 { zeros(z,2,N as int); two_limbs(z); }
}

/// Dropping limbs that are zero, or adding some, keeps the value.
pub proof fn resized<const M: usize, const N: usize>(a: [u64; M], z: [u64; N], n: int)
    requires value(a,M as int) < weight(N as int), n == (if M < N { M as int } else { N as int }),
        forall|k: int| 0 <= k < n ==> z[k] == a[k], forall|k: int| n <= k < N ==> z[k] == 0,
    ensures value(z,N as int) == value(a,M as int),
{
    shared(a,z,n);
    zeros(z,n,N as int);
    if M > N { small(a,N as int,M as int); }
}

/// A value below a weight has no higher limbs.
proof fn small<const M: usize>(a: [u64; M], n: int, m: int)
    requires 0 <= n <= m <= M, value(a,m) < weight(n),
    ensures value(a,m) == value(a,n),
    decreases m-n,
{
    if n < m {
        if a[m-1] != 0 { tight(a,m); lighter(n,m-1); }
        assert(a[m-1]*weight(m-1) == 0) by(nonlinear_arith) requires a[m-1] == 0;
        small(a,n,m-1);
    }
}
}

verus! {
/// Bounds of any array, and the value of one filled with zeros.
pub proof fn limits<const N: usize>()
    ensures forall|z: [u64; N]| 0 <= #[trigger] value(z,N as int) < weight(N as int),
        forall|z: [u64; N]| (forall|i: int| 0 <= i < N ==> z[i] == 0) ==> #[trigger] value(z,N as int) == 0,
        weight(N as int) >= 1,
{
    positive(N as int);
    assert forall|z: [u64; N]| 0 <= #[trigger] value(z,N as int) < weight(N as int) by { bounded(z,N as int); }
    assert forall|z: [u64; N]| (forall|i: int| 0 <= i < N ==> z[i] == 0) implies #[trigger] value(z,N as int) == 0 by {
        zeros(z,0,N as int);
    }
}

/// Table entry k covers every number below 10^k 10^p.
pub(crate) proof fn covered_near<const N: usize>(t: Reciprocal<N>, k: int, p: int, m: int)
    requires sound_near(t,k,p), 0 <= m < ten(k)*ten(p),
    ensures covers_near(t,ten(p),m), value(t.divisor,N as int) == ten(k), 2*ten(k) <= weight(N as int),
{}
pub(crate) proof fn covered_far<const N: usize>(t: Far<N>, k: int, p: int, m: int)
    requires sound_far(t,k,p), 0 <= m < ten(k)*ten(p),
    ensures covers_far(t,ten(k),ten(p),m), 2*ten(k) <= weight(N as int)*weight(N as int),
{}

pub proof fn one()
    ensures ten(0) == 1,
{ lemma_pow0(10); }

/// Powers of ten grow.
pub proof fn higher(n: int, m: int)
    requires 0 <= n <= m,
    ensures 1 <= ten(n) <= ten(m), n < m ==> 10*ten(n) <= ten(m), ten(0) == 1, ten(1) == 10,
{
    lemma_pow0(10); lemma_pow1(10);
    lemma_pow_positive(10,n as nat);
    lemma_pow_increases(10,n as nat,m as nat);
    if n < m { joins(n,1); lemma_pow_increases(10,(n+1) as nat,m as nat); }
}

/// Remainder of a division by a power of ten.
pub proof fn proper(m: int, n: int)
    requires 0 <= n, 0 <= m,
    ensures 0 <= m%ten(n) < ten(n), 0 <= m/ten(n), m == ten(n)*(m/ten(n))+m%ten(n),
{
    higher(0,n);
    lemma_fundamental_div_mod(m,ten(n));
    vstd::arithmetic::div_mod::lemma_div_pos_is_pos(m,ten(n));
}

/// Twice a remainder in two halves.
pub proof fn doubled_pair<const N: usize>(rem: ([u64; N], [u64; N]), lo: [u64; N], hi: [u64; N], carry: bool, d: int)
    requires value(lo,N as int)+bit(carry)*weight(N as int) == 2*value(rem.0,N as int),
        exists|c: bool| value(hi,N as int)+#[trigger] bit(c)*weight(N as int) == 2*value(rem.1,N as int)+bit(carry),
        whole(rem.0,rem.1) < d, 2*d <= weight(N as int)*weight(N as int),
    ensures whole(lo,hi) == 2*whole(rem.0,rem.1),
{
    let w = weight(N as int);
    let c = choose|c: bool| value(hi,N as int)+#[trigger] bit(c)*w == 2*value(rem.1,N as int)+bit(carry);
    pair_below(lo,hi);
    let (x,y) = (value(rem.1,N as int),value(hi,N as int));
    assert((2*x+bit(carry))*w == 2*(x*w)+bit(carry)*w) by(nonlinear_arith);
    assert((y+bit(c)*w)*w == y*w+bit(c)*(w*w)) by(nonlinear_arith);
}

/// Both halves of zero are zero.
pub proof fn empty<const N: usize>(lo: [u64; N], hi: [u64; N])
    ensures (whole(lo,hi) == 0) == (value(lo,N as int) == 0 && value(hi,N as int) == 0),
{
    bounded(lo,N as int); bounded(hi,N as int);
    let (y,w) = (value(hi,N as int),weight(N as int));
    assert((y*w == 0) == (y == 0) && y*w >= 0) by(nonlinear_arith) requires y >= 0, w >= 1;
}

/// The value of a number whose upper half is zero.
pub proof fn blank<const N: usize>(lo: [u64; N], hi: [u64; N])
    requires forall|i: int| 0 <= i < N ==> hi[i] == 0,
    ensures whole(lo,hi) == value(lo,N as int),
{ zeros(hi,0,N as int); assert(0*weight(N as int) == 0); }

/// The value of one word.
pub proof fn unit<const N: usize>()
    requires N > 0,
    ensures forall|z: [u64; N]| (forall|i: int| 1 <= i < N ==> z[i] == 0) ==> #[trigger] value(z,N as int) == z[0],
{
    assert forall|z: [u64; N]| (forall|i: int| 1 <= i < N ==> z[i] == 0) implies #[trigger] value(z,N as int) == z[0] by {
        zeros(z,1,N as int); single(z);
    }
}

/// Every number has at most 16 digits above the largest cut.
pub(crate) proof fn reach<C: Layout<M>, const M: usize>(m: ([u64; M], [u64; M]))
    requires tables::<C,M>(),
    ensures ({ let p = C::CUT@.len()-3; whole(m.0,m.1) < ten(2*p-1)*ten(16) && ten(16) <= ten(p)
        && whole(m.0,m.1) < ten(2*p-1)*ten(p) && 0 <= whole(m.0,m.1) && 2*ten(p) <= weight(M as int) && ten(p) >= 1 }),
{
    let p = C::CUT@.len()-3;
    longest(m.0,m.1,C::TEN@.len() as int);
    higher(0,2*p-1); higher(16,p);
    let (a,b,c) = (ten(2*p-1),ten(16),ten(p));
    assert(a*b <= a*c) by(nonlinear_arith) requires a >= 1, b <= c;
    joins(2*p-1,16);
    higher(C::TEN@.len() as int,2*p+15); higher(16,p); higher(0,p);
    assert(sound_near(C::CUT@[1],1,p));
    precise(ten(1),value(C::CUT@[1].factor,M as int),C::CUT@[1].shift as int,ten(p),weight(M as int));
}

/// The precision of the tables fits the limbs with a bit to spare.
proof fn precise(d: int, c: int, s: int, x: int, w: int)
    requires sound(d,c,s,x,w), w >= 0,
    ensures 2*x <= w,
{
    vstd::arithmetic::power2::lemma_pow2_pos(s as nat);
    assert(2*x <= w) by(nonlinear_arith) requires 2*x*d <= w*(d-two(s)), two(s) >= 1, w >= 0, d >= 1;
}

/// The quotient of the largest cut has at most 16 digits.
pub proof fn first_cut(m: int, n: int, left: int, p: int)
    requires 0 <= m < ten(n)*ten(16), 0 <= n, 0 < left, 16 <= p,
    ensures 0 <= m/ten(n) < ten(16), ten(16) <= ten(p), ten(16) <= ten(left)*ten(p),
{
    proper(m,n); higher(16,p); higher(0,left); higher(0,p);
    let (d,q,z,b) = (ten(n),m/ten(n),ten(16),ten(p));
    assert(q < z) by(nonlinear_arith) requires m == d*q+m%d, 0 <= m%d, m < d*z, d >= 1;
    assert(ten(left)*b >= b) by(nonlinear_arith) requires ten(left) >= 1, b >= 1;
}

/// Cut n places and then k more.
pub proof fn two_cuts(m: int, n: int, k: int, tail: bool)
    requires 0 <= m, 1 <= n, 1 <= k,
    ensures ({ let (q,d,all) = (m/ten(n),ten(k),ten(n+k));
        m/all == q/d && (m%all == 0) == (m%ten(n) == 0 && q%d == 0)
        && side(m%all,all,tail) == side(q%d,d,tail || m%ten(n) != 0) }),
{
    proper(m,n); joins(n,k); joins(k-1,1); lemma_pow1(10);
    let (a,b) = (ten(n),ten(k));
    let q = m/a;
    proper(q,k);
    let (x,z,y) = (m%a,q/b,q%b);
    let h = 5*ten(k-1);
    assert(b == 2*h);
    let rest = a*y+x;
    assert(m == (a*b)*z+rest && 0 <= rest < a*b) by(nonlinear_arith)
        requires m == a*q+x, q == b*z+y, rest == a*y+x, 0 <= x < a, 0 <= y <= b-1;
    assert(a*b >= 1) by(nonlinear_arith) requires a >= 1, b >= 1;
    lemma_fundamental_div_mod_converse(m,a*b,z,rest);
    assert((rest == 0) == (y == 0 && x == 0)) by(nonlinear_arith) requires rest == a*y+x, 0 <= x, a >= 1, y >= 0;
    assert(a*b == 2*(a*h)) by(nonlinear_arith) requires b == 2*h;
    if y < h { assert(rest < a*h) by(nonlinear_arith) requires rest == a*y+x, y <= h-1, x < a, a >= 1; }
    else if y > h { assert(rest > a*h) by(nonlinear_arith) requires rest == a*y+x, y >= h+1, x >= 0, a >= 1; }
}

/// Sixteen digits vanish below more places than the largest cut.
pub proof fn far_below(q: int, k: int, p: int)
    requires 0 <= q < ten(16), 16 <= p, k > 2*p-1,
    ensures q/ten(k) == 0, q%ten(k) == q, 2*q < ten(k),
{
    higher(16,k);
    lemma_fundamental_div_mod_converse(q,ten(k),0,q);
}

/// The quotient of the last cut.
pub proof fn narrow(m: int, n: int, p: int)
    requires 0 <= m < ten(n)*ten(p), 0 <= n, 0 <= p,
    ensures 0 <= m/ten(n) < ten(p), 0 <= m%ten(n) < ten(n),
{
    proper(m,n);
    let (d,q,z) = (ten(n),m/ten(n),ten(p));
    assert(q < z) by(nonlinear_arith) requires m == d*q+m%d, 0 <= m%d, m < d*z, d >= 1;
}

/// The recursive count agrees with the enclosing powers.
pub proof fn counted(m: int, n: int)
    requires 1 <= n, ten(n-1) <= m < ten(n),
    ensures count(m) == n,
    decreases n,
{
    higher(0,n-1); joins(n-1,1);
    if n == 1 { assert(count(0) == 0); assert(m/10 == 0); } else {
        joins(n-2,1);
        counted(m/10,n-1);
    }
}

/// The quotient has at most p digits, and is nonzero unless the least
/// exponent decides.
pub proof fn quotient(p: int, emax: int, m: int, len: int, e: int)
    requires 1 <= p, 1 <= len, ten(len-1) <= m < ten(len),
    ensures ({ let n = dropped(p,emax,len,e); let q = m/ten(n);
        0 <= n && 0 <= q < ten(p) && m < ten(n)*ten(p) && 0 <= m%ten(n) < ten(n)
        && (e+n > 2-emax-p ==> q > 0) && (n == 0 ==> q == m && m%ten(n) == 0) && 2-emax-p <= e+n
        && 1 <= ten(p-1) && 10*ten(p-1) == ten(p) }),
{
    let n = dropped(p,emax,len,e);
    higher(0,len-1); joins(n,p); higher(len,n+p); joins(p-1,1); higher(0,1);
    narrow(m,n,p); proper(m,n);
    let (d,q) = (ten(n),m/ten(n));
    if n == 0 { assert(1*q == q); }
    if e+n > 2-emax-p {
        higher(n,len-1);
        if q == 0 { assert(d*q == 0) by(nonlinear_arith) requires q == 0; }
    }
}

/// Tables of a higher precision cover the quotients of a lower one.
pub proof fn widened(m: int, n: int, p: int, all: int)
    requires m < ten(n)*ten(p), 0 <= n, 0 <= p <= all,
    ensures m < ten(n)*ten(all),
{
    higher(0,n); higher(p,all);
    let (d,a,b) = (ten(n),ten(p),ten(all));
    assert(d*a <= d*b) by(nonlinear_arith) requires d >= 1, a <= b;
}

/// A number below the weight of its lower half has no upper half.
pub proof fn halved<const N: usize>(lo: [u64; N], hi: [u64; N])
    requires whole(lo,hi) < weight(N as int),
    ensures value(lo,N as int) == whole(lo,hi), value(hi,N as int) == 0,
{
    bounded(lo,N as int); bounded(hi,N as int);
    let (y,w) = (value(hi,N as int),weight(N as int));
    if y >= 1 { assert(y*w >= w) by(nonlinear_arith) requires y >= 1, w >= 1; }
    assert(y == 0 ==> y*w == 0) by(nonlinear_arith);
}

pub(crate) proof fn settled_zero(p: int, emax: int, neg: bool, e: int, tail: bool, r: Rounding, z: Seen, status: u16)
    requires z.neg == neg, !z.infinite, z.coeff == 0, ({ let (low,high) = (2-emax-p,emax+1-p);
        z.e == (if e < low { low } else if e > high { high } else { e })
        && status == flags(e != z.e,false,false,false,false) }),
    ensures outcome(p,emax,neg,0,e,tail,r,z,status),
{ reveal(outcome); }

/// The parts of [`round`] make up its contract. The rounded quotient is raw,
/// and x 10^f is its value after a carry.
pub(crate) proof fn settled(p: int, emax: int, neg: bool, m: int, e: int, tail: bool, r: Rounding,
    raw: int, x: int, f: int, overflow: bool, z: Seen, status: u16)
    requires 1 <= p, p <= emax, m > 0, z.neg == neg, ({
        let (low,high,limit,len) = (2-emax-p,emax+1-p,ten(p),count(m));
        let n = dropped(p,emax,len,e);
        let (d,rest) = (ten(n),m%ten(n));
        let (lost,tiny,carry) = (rest != 0 || tail,e+len-1 < 1-emax,raw == limit);
        &&& raw == m/d+bit(lost && increment(r,neg,m/d,side(rest,d,tail)))
        &&& 0 <= raw <= limit && 0 < ten(p-1) < limit && (raw == 0 ==> f == low) && low <= f
        &&& x == (if carry { ten(p-1) } else { raw }) && f == e+n+bit(carry)
        &&& if overflow {
            f > high && x*ten(f-high) >= limit && status == flags(false,n > 0,lost,tiny,true)
            && z.infinite == to_infinity(r,neg)
            && if z.infinite { z.coeff == 0 && z.e == 0 } else { z.coeff == limit-1 && z.e == high }
        } else {
            !z.infinite && z.e == (if f > high { high } else { f })
            && z.coeff == (if f > high { x*ten(f-high) } else { x }) && 0 <= z.coeff < limit
            && status == flags(z.e != f || z.coeff == 0,n > 0,lost,tiny,false)
        }
    }),
    ensures outcome(p,emax,neg,m,e,tail,r,z,status),
{
    reveal(outcome);
    let high = emax+1-p;
    if f > high {
        higher(0,f-high);
        let t = ten(f-high);
        assert(x > 0 ==> x*t > 0) by(nonlinear_arith) requires t >= 1;
    }
}

/// Dropping the excess digits leaves exactly p.
pub proof fn leading(m: int, n: int, p: int)
    requires 0 <= n, 1 <= p, ten(n+p-1) <= m,
    ensures ten(p-1) <= m/ten(n), 1 <= ten(p-1),
{
    higher(0,n); higher(0,p-1); higher(0,n+p-1); joins(n,p-1); proper(m,n);
    let (d,a,q) = (ten(n),ten(p-1),m/ten(n));
    assert(a <= q) by(nonlinear_arith) requires d*a <= m, m == d*q+m%d, m%d < d, d >= 1;
}

/// Numbers below 10^p have at most p digits.
proof fn counts(m: int, p: int)
    requires 0 <= p, 0 < m < ten(p),
    ensures 1 <= count(m) <= p,
    decreases p,
{
    higher(0,p);
    joins(p-1,1); lemma_pow1(10);
    if m/10 > 0 { counts(m/10,p-1); } else { assert(count(m/10) == 0); }
}

/// A number that fits stays as it is, in every rounding mode.
pub(crate) proof fn untouched(p: int, emax: int, neg: bool, m: int, e: int)
    requires 1 <= p <= emax, 0 <= m < ten(p), 1-emax <= e <= emax+1-p,
    ensures forall|r: Rounding| #[trigger] outcome(p,emax,neg,m,e,false,r,Seen { neg, infinite: false, coeff: m, e },0),
{
    assert forall|r: Rounding| #[trigger] outcome(p,emax,neg,m,e,false,r,Seen { neg, infinite: false, coeff: m, e },0) by {
        let z = Seen { neg, infinite: false, coeff: m, e };
        if m == 0 { settled_zero(p,emax,neg,e,false,r,z,0); } else {
            counts(m,p); higher(0,0); joins(p-1,1); higher(0,p-1);
            assert(m/1 == m && m%1 == 0);
            settled(p,emax,neg,m,e,false,r,m,m,e,false,z,0);
        }
    }
}

pub proof fn both_flags()
    ensures 1u16 << 8 == 256, 1u16 << 8 | 1u16 << 5 == 288,
{ assert(1u16 << 8 == 256 && 1u16 << 8 | 1u16 << 5 == 288) by(bit_vector); }

/// Coefficients fit the limbs of the tables.
pub(crate) proof fn fits<C: Layout<M>, const M: usize>(p: int)
    requires tables::<C,M>(), 1 <= p <= C::CUT@.len()-3,
    ensures ten(p) < weight(M as int), ten(p) <= ten(C::CUT@.len()-3), M > 0,
{
    reach::<C,M>(([0; M],[0; M]));
    higher(p,C::CUT@.len()-3);
}

/// Zeros appended to a number of len digits fit exactly if p leaves room.
pub proof fn appended(x: int, len: int, zeros: int, p: int)
    requires 0 < x < ten(p), 0 <= len, x < ten(len), len > 0 ==> ten(len-1) <= x, 1 <= zeros, 1 <= p,
    ensures 1 <= len <= p, len+zeros <= p ==> x*ten(zeros) < ten(p) && zeros < p,
        len+zeros > p ==> x*ten(zeros) >= ten(p),
{
    higher(0,0);
    if len > p { higher(p,len-1); }
    higher(0,zeros);
    let (a,b,z) = (ten(len-1),ten(len),ten(zeros));
    joins(len,zeros); joins(len-1,zeros);
    if len+zeros <= p {
        higher(len+zeros,p);
        assert(x*z < b*z) by(nonlinear_arith) requires x < b, z >= 1;
    } else {
        higher(p,len-1+zeros);
        assert(x*z >= a*z) by(nonlinear_arith) requires x >= a, z >= 1;
    }
}

/// A product below the weight needs only the lower half of its factor.
pub proof fn lower_half<const N: usize>(t: ([u64; N], [u64; N]), x: int, limit: int)
    requires 0 < x, 0 <= x*whole(t.0,t.1) < limit <= weight(N as int),
    ensures value(t.0,N as int) == whole(t.0,t.1), (x*whole(t.0,t.1))%weight(N as int) == x*whole(t.0,t.1),
{
    let (v,w) = (whole(t.0,t.1),weight(N as int));
    bounded(t.0,N as int); bounded(t.1,N as int);
    let y = value(t.1,N as int);
    assert(v < w) by(nonlinear_arith) requires 0 < x, x*v < w, w >= 1;
    if y >= 1 { assert(y*w >= w) by(nonlinear_arith) requires y >= 1, w >= 1; }
    assert(y == 0 ==> y*w == 0) by(nonlinear_arith);
    vstd::arithmetic::div_mod::lemma_small_mod((x*v) as nat,w as nat);
}
}
