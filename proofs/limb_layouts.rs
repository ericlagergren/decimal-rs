//! The final rounding for each storage width, and its agreement with the
//! contract of the 128-bit rounding.
use vstd::{
    arithmetic::power::pow,
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecNeg, SpecOrd, SpecShl,
        SpecSub, View, int, nat, verus,
    },
    slice::SliceAdditionalSpecFns,
};

use crate::{
    Kind, Rounding, Status, Value,
    contract::{flags, increment, round_input, round_result, round_view, to_infinity},
    encoding::{Decoded, Format},
    finish::steps::{Rounded, Unrounded, round},
    kernel::{K32, K64, K96, K128, K256, Layout},
    limb_cuts::{complete, sound_far, sound_near, tens},
    limb_math::high,
    limb_rounding::{
        Seen, blank, count, counted, dropped, higher, input, outcome, seen, shape, side, tables,
        ten, unit,
    },
    limb_steps::{bit, value},
};

verus! {
/// Every entry of the tables of a layout: len powers of ten, reciprocals for
/// quotients below 10^p, and the bounds of a coefficient.
pub(crate) open spec fn entries<T: Layout<N>, const N: usize>(p: int, first: int, len: int) -> bool {
    &&& T::TEN@.len() == len && tens(T::TEN@)
    &&& T::CUT@.len() == p+3 && T::FIRST == first && T::FAR@.len() == 2*p-first
    &&& forall|k: int| 1 <= k < p+3 ==> sound_near(#[trigger] T::CUT@[k],k,p)
    &&& forall|k: int| 0 <= k < 2*p-first ==> sound_far(#[trigger] T::FAR@[k],first+k,p)
    &&& value(T::LIMIT,N as int) == ten(T::P as int) && value(T::DECADE,N as int) == ten(T::P-1)
}

// Verus cannot read the tables that the compiler computes. The test
// `entries_are_sound` of the layouts checks these statements for every entry.
pub(crate) axiom fn entries_32()
    ensures entries::<K32,1>(16,7,39);
pub(crate) axiom fn entries_64()
    ensures entries::<K64,1>(16,7,39);
pub(crate) axiom fn entries_96()
    ensures entries::<K96,2>(34,25,78);
pub(crate) axiom fn entries_128()
    ensures entries::<K128,2>(34,25,78);
pub(crate) axiom fn entries_256()
    ensures entries::<K256,4>(70,70,155);

/// The other parameters follow from the storage size.
pub(super) proof fn shape_32()
    ensures shape::<K32,1>(), K32::P == 7, K32::EMAX == 96, K32::CUT@.len() == 19,
{
    entries_32();
    assert(K32::K == 32 && 3i64 << 5 == 96) by { assert(3i64 << 5 == 96) by(bit_vector); }
}

pub(super) proof fn shape_64()
    ensures shape::<K64,1>(), K64::P == 16, K64::EMAX == 384, K64::CUT@.len() == 19,
{
    entries_64();
    assert(K64::K == 64 && 3i64 << 7 == 384) by { assert(3i64 << 7 == 384) by(bit_vector); }
}

pub(super) proof fn shape_96()
    ensures shape::<K96,2>(), K96::P == 25, K96::EMAX == 1536, K96::CUT@.len() == 37,
{
    entries_96();
    assert(K96::K == 96 && 3i64 << 9 == 1536) by { assert(3i64 << 9 == 1536) by(bit_vector); }
}

pub(crate) proof fn shape_128()
    ensures shape::<K128,2>(), K128::P == 34, K128::EMAX == 6144, K128::CUT@.len() == 37,
{
    entries_128();
    assert(K128::K == 128 && 3i64 << 11 == 6144) by { assert(3i64 << 11 == 6144) by(bit_vector); }
}

pub(super) proof fn shape_256()
    ensures shape::<K256,4>(), K256::P == 70, K256::EMAX == 1572864, K256::CUT@.len() == 73,
{
    entries_256();
    assert(K256::K == 256 && 3i64 << 19 == 1572864) by { assert(3i64 << 19 == 1572864) by(bit_vector); }
}

/// The preconditions on the types of [`round`] and its shorter paths.
pub(crate) open spec fn pairing<T: Layout<N>, C: Layout<M>, const N: usize, const M: usize>() -> bool {
    shape::<T,N>() && tables::<C,M>() && T::P <= C::CUT@.len()-3
}

/// Each pairing of a result with the tables of 256 or 512 bits, and with its
/// own tables.
pub(crate) proof fn pairings()
    ensures pairing::<K32,K128,1,2>(), pairing::<K64,K128,1,2>(), pairing::<K96,K128,2,2>(), pairing::<K128,K128,2,2>(),
        pairing::<K32,K256,1,4>(), pairing::<K64,K256,1,4>(), pairing::<K96,K256,2,4>(), pairing::<K128,K256,2,4>(),
        pairing::<K256,K256,4,4>(), pairing::<K32,K32,1,1>(), pairing::<K64,K64,1,1>(), pairing::<K96,K96,2,2>(),
{ shape_32(); shape_64(); shape_96(); shape_128(); shape_256(); }

/// The fields that a limb result stands for.
pub(crate) open spec fn fields(z: Seen, w: Decoded) -> bool {
    w.neg == z.neg && w.kind == (if z.infinite { Kind::Infinite } else { Kind::Finite }) && w.coeff == z.coeff
        && w.exp == z.e
}

/// [`agrees`] for a number that is not zero.
proof fn agrees_nonzero(f: Format, v: Value, r: Rounding, z: Seen, w: Decoded, status: Status)
    requires round_input(f,v), high(v.m.a,0) != 0,
    ensures input(f.p as int,f.emax as int,high(v.m.a,0),v.e as int,v.tail),
        outcome(f.p as int,f.emax as int,v.neg,high(v.m.a,0),v.e as int,v.tail,r,z,status.0) && fields(z,w)
            ==> round_result(f,v,r,(w,status)),
{
    hide(increment); hide(to_infinity); hide(flags);
    let (p,emax,m,e,len) = (f.p as int,f.emax as int,high(v.m.a,0),v.e as int,v.m.digits as int);
    reveal(outcome);
    if len >= 1 { higher(0,len-1); }
    counted(m,len);
    crate::limb_rounding::quotient(p,emax,m,len,e);
    crate::contract::round_cut(f,v);
    crate::contract::power_bound(p as nat);
    let n = dropped(p,emax,len,e);
    let (d,limit,high) = (ten(n),ten(p),emax+1-p);
    let (q,rest) = (m/d,m%d);
    let view = round_view(f,v);
    assert(view.shift == n && view.quotient == Some(q as u128));
    assert(view.lost == (rest != 0 || v.tail) && view.half == side(rest,d,v.tail));
    let raw = q+bit(view.lost && increment(r,v.neg,q,view.half));
    let carry = raw == limit;
    assert(limit/10 == ten(p-1));
    let (c,x) = (if carry { ten(p-1) } else { raw },e+n+bit(carry));
    // The upper limit of finish on the exponent is implied by the one on
    // the coefficient.
    if x >= high+p {
        higher(p,x-high); let t = ten(x-high);
        assert(c*t >= t) by(nonlinear_arith) requires c >= 1, t >= 1;
    }
}

/// The contract of the limb rounding is at least that of `Format::round`.
/// It accepts every number that `Format::round` accepts, and its result has
/// the same fields and status.
pub(crate) proof fn agrees(f: Format, v: Value, r: Rounding, z: Seen, w: Decoded, status: Status)
    requires round_input(f,v),
    ensures input(f.p as int,f.emax as int,high(v.m.a,0),v.e as int,v.tail),
        outcome(f.p as int,f.emax as int,v.neg,high(v.m.a,0),v.e as int,v.tail,r,z,status.0) && fields(z,w)
            ==> round_result(f,v,r,(w,status)),
{
    hide(increment); hide(to_infinity);
    if high(v.m.a,0) != 0 {
        agrees_nonzero(f,v,r,z,w,status);
    } else {
        reveal(outcome);
        if v.m.digits >= 1 { higher(0,v.m.digits-1); }
    }
}

/// The contract leaves one result and one status.
pub(crate) proof fn unique(p: int, emax: int, neg: bool, m: int, e: int, tail: bool, r: Rounding,
    a: Seen, s: u16, b: Seen, t: u16)
    requires outcome(p,emax,neg,m,e,tail,r,a,s), outcome(p,emax,neg,m,e,tail,r,b,t),
    ensures a == b, s == t,
{ reveal(outcome); }


/// Round one word to a 32-bit decimal. The assumptions of [`round`] hold.
fn decimal32(neg: bool, m: u64, e: i64, tail: bool, r: Rounding) -> (z: (Rounded<1>, Status))
    requires input(7,96,m as int,e as int,tail),
    ensures outcome(7,96,neg,m as int,e as int,tail,r,seen(z.0),z.1.0),
{
    let x = Unrounded::<2> { neg, m: ([m, 0], [0, 0]), e, tail };
    proof {
        pairings(); shape_32();
        unit::<2>(); blank(x.m.0,x.m.1);
    }
    round::<K32, K128, 1, 2>(x, r)
}

/// The contract decides concrete results.
proof fn examples(z: Seen, s: u16)
    ensures
        // A tie of eight digits, which a tail turns into an increment.
        outcome(7,96,false,99999985,0,false,Rounding::HalfDown,z,s)
            ==> z == (Seen { neg: false, infinite: false, coeff: 9999998, e: 1 }) && s == 288,
        outcome(7,96,false,99999985,0,true,Rounding::HalfDown,z,s)
            ==> z == (Seen { neg: false, infinite: false, coeff: 9999999, e: 1 }) && s == 288,
        // A carry to the next decade.
        outcome(7,96,false,99999995,0,false,Rounding::HalfEven,z,s)
            ==> z == (Seen { neg: false, infinite: false, coeff: 1000000, e: 2 }) && s == 288,
        // Gradual underflow.
        outcome(7,96,true,15,-102,false,Rounding::HalfEven,z,s)
            ==> z == (Seen { neg: true, infinite: false, coeff: 2, e: -101 }) && s == 1824,
        // Zeros appended below the largest exponent, and directed overflow.
        outcome(7,96,false,1,96,false,Rounding::HalfEven,z,s)
            ==> z == (Seen { neg: false, infinite: false, coeff: 1000000, e: 90 }) && s == 1,
        outcome(7,96,false,1,97,false,Rounding::Down,z,s)
            ==> z == (Seen { neg: false, infinite: false, coeff: 9999999, e: 90 }) && s == 416,
        outcome(7,96,false,1,97,false,Rounding::Up,z,s)
            ==> z == (Seen { neg: false, infinite: true, coeff: 0, e: 0 }) && s == 416,
        // A negative zero.
        outcome(7,96,true,0,1000,false,Rounding::Up,z,s)
            ==> z == (Seen { neg: true, infinite: false, coeff: 0, e: 90 }) && s == 1,
        input(7,96,99999985,0,true), input(7,96,99999995,0,false), input(7,96,15,-102,false), input(7,96,1,97,false),
{
    reveal(outcome); reveal_with_fuel(pow,9);
    assert(ten(0) == 1 && ten(1) == 10 && ten(6) == 1000000 && ten(7) == 10000000 && ten(8) == 100000000);
    counted(99999985,8); counted(99999995,8); counted(15,2); counted(1,1);
    assert(dropped(7,96,8,0) == 1 && dropped(7,96,2,-102) == 1 && dropped(7,96,1,96) == 0 && dropped(7,96,1,97) == 0);
}
}
