//! Proofs for rounding a cut to a precision and an exponent range.
use vstd::{
    arithmetic::{
        div_mod::lemma_fundamental_div_mod,
        power::{lemma_pow_increases, lemma_pow_positive, pow},
    },
    array::ArrayAdditionalSpecFns,
    prelude::{
        Seq, SpecAdd, SpecBitAnd, SpecBitOr, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul,
        SpecNeg, SpecOrd, SpecShl, SpecShr, SpecSub, View, int, nat, verus,
    },
    slice::SliceAdditionalSpecFns,
};

use crate::{
    Rounding, Status,
    limb_cuts::{covers_near, is_ten, sound_near, tens, units},
    limb_loops::whole,
    limb_steps::{base, bit, bounded, positive, value, weight, zeros},
    limb_sums::{joins, one_power},
    nearest::{Limits, Rounded},
};

verus! {
/// Exponents stay far enough from the ends of i64 to add a cut.
pub open spec const FAR: int = 2305843009213693952;

/// The order of a remainder relative to half of the divisor.
pub open spec fn side(rem: int, d: int) -> int { if 2*rem < d { -1 } else if 2*rem == d { 0 } else { 1 } }

/// Whether an inexact magnitude with quotient q moves away from zero.
pub open spec fn away(r: Rounding, neg: bool, q: int, side: int) -> bool {
    match r {
        Rounding::HalfEven => side > 0 || (side == 0 && q%2 == 1),
        Rounding::HalfUp => side >= 0,
        Rounding::HalfDown => side > 0,
        Rounding::Up => true,
        Rounding::Down => false,
        Rounding::Ceiling => !neg,
        Rounding::Floor => neg,
        Rounding::ZeroFiveUp => q%10 == 0 || q%10 == 5,
    }
}

/// The magnitude v in units of u, rounded to an integer.
pub open spec fn rounded(neg: bool, v: int, u: int, r: Rounding) -> int {
    v/u+(if v%u != 0 && away(r,neg,v/u,side(v%u,u)) { 1int } else { 0 })
}

/// The parameters and tables of a format fit together.
pub(crate) open spec fn valid<'a, const N: usize>(f: Limits<'a, N>) -> bool {
    1 <= f.p && 0 <= f.top <= FAR && 1 <= f.cut.len() && f.p+f.cut.len() <= f.ten.len() <= FAR
    && tens(f.ten@)
    && value(f.limit,N as int) == pow(10,f.p as nat) && value(f.decade,N as int) == pow(10,(f.p-1) as nat)
    && exists|wide: int| #[trigger] reaches(f,wide)
}

/// The table is sound for cuts to a shared precision.
pub(crate) open spec fn reaches<'a, const N: usize>(f: Limits<'a, N>, wide: int) -> bool {
    f.p <= wide && forall|k: int| 1 <= k < f.cut.len() ==> sound_near(#[trigger] f.cut[k],k,wide)
}

/// The result of rounding v times 10^exp, with k digits too many.
pub(crate) open spec fn long<'a, const N: usize>(f: Limits<'a, N>, neg: bool, v: int, exp: int, r: Rounding,
    k: int, z: Option<Rounded<N>>) -> bool {
    let (u,one) = (pow(10,k as nat),pow(10,f.p as nat));
    let n = rounded(neg,v,u,r);
    // A carry to the next power of ten needs one digit less.
    let (c,e) = if n == one { (pow(10,(f.p-1) as nat),exp+k+1) } else { (n,exp+k) };
    1 <= k && pow(10,(f.p+k-1) as nat) <= v < pow(10,(f.p+k) as nat)
    && pow(10,(f.p-1) as nat) <= c < one
    && match z {
        None => exp+k < 0,
        Some(z) => exp+k >= 0 && z.over == (e > f.top) && (!z.over ==> z.exp == e && value(z.coeff,N as int) == c
            && z.flags.0 == if v%u == 0 { Status::ROUNDED.0 } else { Status::ROUNDED.0 | Status::INEXACT.0 }),
    }
}

/// The complete result of rounding v times 10^exp.
pub(crate) open spec fn outcome<'a, const N: usize>(f: Limits<'a, N>, neg: bool, v: int, exp: int, r: Rounding,
    z: Option<Rounded<N>>) -> bool {
    if v < pow(10,f.p as nat) {
        match z {
            None => exp < 0 || exp > f.top,
            Some(z) => 0 <= exp <= f.top && !z.over && z.exp == exp && value(z.coeff,N as int) == v
                && z.flags.0 == if v != 0 && v*pow(10,exp as nat) < pow(10,(f.p-1) as nat) { Status::SUBNORMAL.0 }
                    else { Status::EMPTY.0 },
        }
    } else {
        exists|k: int| #[trigger] long(f,neg,v,exp,r,k,z)
    }
}

pub proof fn start(c: int)
    ensures c*weight(0) == c,
{ one_power(); assert(c*1 == c); }

pub proof fn doubled(x: u64, c: u64)
    requires c <= 1,
    ensures (x << 1 | c)+(x >> 63)*base() == 2*x+c, x >> 63 <= 1,
{
    assert((x << 1 | c) as u128+(x >> 63) as u128*18446744073709551616u128 == 2*(x as u128)+c as u128) by(bit_vector)
        requires c <= 1;
    assert(x >> 63 <= 1) by(bit_vector);
}

pub proof fn doubled_step(z: int, a: int, x: int, y: int, from: int, to: int, w: int)
    requires y+to*base() == 2*x+from,
    ensures y*w+to*(w*base()) == 2*(x*w)+from*w,
{
    assert((y+to*base())*w == (2*x+from)*w);
    assert((y+to*base())*w == y*w+to*(w*base())) by(nonlinear_arith);
    assert((2*x+from)*w == 2*(x*w)+from*w) by(nonlinear_arith);
}

/// Every weight is one more than a multiple of five, and all but the first
/// are even.
proof fn weight_residues(n: int) -> (k: (int,int))
    requires 0 <= n,
    ensures weight(n) == 5*k.0+1, n > 0 ==> weight(n) == 2*k.1,
    decreases n,
{
    one_power();
    if n == 0 { (0,0) } else {
        let (a,_) = weight_residues(n-1);
        assert(base() == 5*3689348814741910323+1);
        let w = weight(n-1);
        assert(w*base() == 5*(3689348814741910323*w)+w) by(nonlinear_arith) requires base() == 5*3689348814741910323+1;
        assert(w*base() == 2*(9223372036854775808*w)) by(nonlinear_arith) requires base() == 2*9223372036854775808;
        (3689348814741910323*w+a,9223372036854775808*w)
    }
}

/// The end-around carry keeps the residue modulo five.
pub proof fn folded(v: int, sum: int, c: int, x: int, s: int, d: int, i: int)
    requires 0 <= i, v%5 == (sum+c)%5, sum+x+c == s+d*base(),
    ensures (v+x*weight(i))%5 == (s+d)%5,
{
    let (k,_) = weight_residues(i);
    assert(x*weight(i) == 5*(x*k)+x) by(nonlinear_arith) requires weight(i) == 5*k+1;
    assert(d*base() == 5*(d*3689348814741910323)+d);
}

/// Even multiples keep the parity.
proof fn same_parity(v: int, x: int, w: int, k: int)
    requires w == 2*k,
    ensures (v+x*w)%2 == v%2,
{
    let y = x*k;
    assert(x*w == 2*y) by(nonlinear_arith) requires w == 2*k, y == x*k;
}

pub proof fn parity<const N: usize>(a: [u64; N], n: int)
    requires 1 <= n <= N,
    ensures value(a,n)%2 == a[0] as int%2,
    decreases n,
{
    if n == 1 { crate::limb_steps::single(a); } else {
        parity(a,n-1);
        let (_,k) = weight_residues(n-1);
        same_parity(value(a,n-1),a[n-1] as int,weight(n-1),k);
        assert(value(a,n) == value(a,n-1)+a[n-1]*weight(n-1));
    }
}

pub proof fn low_bit(x: u64)
    ensures (x & 1 == 1) == (x%2 == 1),
{ assert((x & 1 == 1) == (x%2 == 1)) by(bit_vector); }

pub proof fn high_part(lo: int, hi: int, w: int)
    requires 0 <= lo < w, 0 <= hi,
    ensures hi != 0 ==> lo+hi*w >= w, hi == 0 ==> lo+hi*w == lo, lo+hi*w >= 0,
{
    units(w);
    if hi != 0 { assert(hi*w >= w) by(nonlinear_arith) requires hi >= 1, w >= 1; }
}

/// Powers of ten grow.
pub proof fn power_order(a: int, b: int)
    requires 0 <= a <= b,
    ensures 1 <= pow(10,a as nat) <= pow(10,b as nat),
{
    lemma_pow_positive(10,a as nat);
    if a < b { lemma_pow_increases(10,a as nat,b as nat); }
}

pub proof fn ordered(a: int, b: int)
    requires 0 <= a, 0 <= b, pow(10,a as nat) < pow(10,b as nat),
    ensures a < b,
{ if b <= a { power_order(b,a); } }

/// The table entry for the smallest normal coefficient fits one half.
pub(crate) proof fn subnormal<'a, const N: usize>(f: Limits<'a, N>, v: int, exp: int)
    requires valid(f), 0 <= exp, 0 <= v, 0 < N,
    ensures exp < f.p-1 ==> f.p-1-exp < f.ten.len()
        && (v < value((f.ten[f.p-1-exp]).0,N as int)) == (v*pow(10,exp as nat) < pow(10,(f.p-1) as nat)),
        exp >= f.p-1 && v != 0 ==> v*pow(10,exp as nat) >= pow(10,(f.p-1) as nat),
{
    let t = pow(10,exp as nat);
    lemma_pow_positive(10,exp as nat);
    if exp < f.p-1 {
        let j = f.p-1-exp;
        assert(is_ten(f.ten@[j],j));
        joins(j,exp); power_order(j,f.p as int);
        let (lo,hi,w) = (value((f.ten[j]).0,N as int),value((f.ten[j]).1,N as int),weight(N as int));
        bounded((f.ten[j]).0,N as int); bounded((f.ten[j]).1,N as int); bounded(f.limit,N as int);
        high_part(lo,hi,w);
        let s = pow(10,j as nat);
        if v < s { assert(v*t < s*t) by(nonlinear_arith) requires v < s, t >= 1; }
        else { assert(v*t >= s*t) by(nonlinear_arith) requires v >= s, t >= 1; }
    } else if v != 0 {
        power_order(f.p-1,exp);
        assert(v*t >= t) by(nonlinear_arith) requires v >= 1, t >= 1;
    }
}

pub(crate) proof fn table_reaches<'a, const N: usize>(f: Limits<'a, N>)
    requires valid(f),
    ensures pow(10,(f.p+f.cut.len()-1) as nat) <= pow(10,(f.ten.len()-1) as nat),
{ power_order(f.p+f.cut.len()-1,f.ten.len()-1); }

/// The digit count selects an entry of the table.
pub proof fn cut_range(v: int, p: int, count: int, len: int)
    requires 1 <= p, 1 <= count, 0 <= len, pow(10,p as nat) <= v < pow(10,(p+count-1) as nat), v < pow(10,len as nat),
        len > 0 ==> pow(10,(len-1) as nat) <= v,
    ensures p < len < p+count,
{
    ordered(p,len);
    ordered(len-1,p+count-1);
}

/// The selected entry covers the magnitude, and its quotient has p digits.
pub(crate) proof fn selected<'a, const N: usize>(f: Limits<'a, N>, k: int, v: int)
    requires valid(f), 1 <= k < f.cut.len(), pow(10,(f.p+k-1) as nat) <= v < pow(10,(f.p+k) as nat),
    ensures exists|x: int| covers_near(f.cut[k],x,v), value((f.cut[k]).divisor,N as int) == pow(10,k as nat),
        2*pow(10,k as nat) <= weight(N as int), pow(10,k as nat) >= 1,
        pow(10,(f.p-1) as nat) <= v/pow(10,k as nat) < pow(10,f.p as nat), 0 <= v%pow(10,k as nat) < pow(10,k as nat),
        pow(10,(f.p-1) as nat) < pow(10,f.p as nat), pow(10,(f.p-1) as nat) >= 1,
{
    let wide = choose|wide: int| #[trigger] reaches(f,wide);
    assert(sound_near(f.cut[k],k,wide));
    let (d,one,low,x) = (pow(10,k as nat),pow(10,f.p as nat),pow(10,(f.p-1) as nat),pow(10,wide as nat));
    joins(k,f.p as int); joins(k,f.p-1); joins(f.p-1,1); power_order(f.p as int,wide);
    crate::limb_loops::ten((f.p-1) as nat,f.p as nat);
    assert(d*one <= d*x) by(nonlinear_arith) requires one <= x, d >= 1;
    assert(covers_near(f.cut[k],x,v));
    lemma_fundamental_div_mod(v,d);
    let (q,rem) = (v/d,v%d);
    assert(q < one) by(nonlinear_arith) requires d*q+rem < d*one, rem >= 0, d >= 1;
    assert(q >= low) by(nonlinear_arith) requires d*q+rem >= d*low, rem < d, d >= 1;
}

/// Rounding stays within the digits of the quotient or carries to the next
/// power of ten.
pub proof fn settled(neg: bool, v: int, d: int, r: Rounding, low: int, one: int)
    requires low <= v/d < one,
    ensures ({ let n = rounded(neg,v,d,r); low <= n <= one && (v%d == 0 ==> n == v/d) }),
{ }
}
