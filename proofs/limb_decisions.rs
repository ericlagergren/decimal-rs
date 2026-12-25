//! Proofs for doubling and rounding decisions on limbs.
use vstd::{
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecBitAnd, SpecBitOr, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecOrd,
        SpecShl, SpecShr, SpecSub, int, verus,
    },
};

use crate::limb_steps::{base, bounded, positive, single, value, weight, zeros};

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

/// Shift one limb left by one, with a bit from below.
pub proof fn doubled(x: u64, c: u64)
    requires c <= 1,
    ensures (x << 1 | c)+(x >> 63)*base() == 2*x+c, x >> 63 <= 1,
{
    let (y,z) = (x << 1 | c,x >> 63);
    assert(z <= 1 && (y as u128)+(z as u128)*18446744073709551616 == 2*(x as u128)+c as u128) by(bit_vector)
        requires c <= 1, y == x << 1 | c, z == x >> 63;
}

/// The radix 2^64 is one modulo five and even.
pub proof fn first_residue<const N: usize>(a: [u64; N])
    requires N > 0,
    ensures value(a,1) == a[0],
{ single(a); }

proof fn unit_residue(n: int) -> (k: int)
    requires 0 <= n,
    ensures weight(n) == 5*k+1, n > 0 ==> weight(n)%2 == 0,
    decreases n,
{
    if n == 0 { 0 } else {
        let k = unit_residue(n-1);
        assert((5*k+1)*base() == 5*(k*base()+3689348814741910323)+1) by(nonlinear_arith);
        assert(((5*k+1)*base())%2 == 0) by(nonlinear_arith)
            requires (5*k+1)*base() == 2*((5*k+1)*9223372036854775808);
        k*base()+3689348814741910323
    }
}


/// Fold one more limb with an end-around carry.
pub proof fn residue<const N: usize>(a: [u64; N], i: int, from: int, to: int, carry: int)
    requires 1 <= i < N, from%5 == value(a,i)%5, value(a,i)%2 == a[0]%2,
        from+a[i] == to-carry+carry*base(),
    ensures to%5 == value(a,i+1)%5, value(a,i+1)%2 == a[0]%2,
{
    let k = unit_residue(i);
    let (x,w) = (a[i] as int,weight(i));
    assert(x*w == 5*(x*k)+x) by(nonlinear_arith) requires w == 5*k+1;
    congruent(value(a,i+1),from+a[i],x*k-from/5+value(a,i)/5,5);
    congruent(from+a[i],to,carry*3689348814741910323,5);
    let h = w/2;
    assert(x*w == 2*(x*h)) by(nonlinear_arith) requires w == 2*h;
    congruent(value(a,i+1),value(a,i),x*h,2);
}

proof fn congruent(x: int, y: int, k: int, m: int)
    requires x == y+m*k, m > 0,
    ensures x%m == y%m,
{ vstd::arithmetic::div_mod::lemma_mod_multiples_vanish(k,y,m); }

/// A digit follows from its residues modulo two and five.
pub proof fn residues(x: int, five: int)
    requires 0 <= five < 5, five == x%5,
    ensures x%10 == if five%2 == x%2 { five } else { five+5 },
{
    let t = x%10;
    congruent(x,t,2*(x/10),5); congruent(x,t,5*(x/10),2);
}

/// A digit follows from its residues modulo two and five.

/// The lowest limb decides whether a number is odd.
pub proof fn parity<const N: usize>(q: [u64; N])
    requires N > 0,
    ensures (q[0] & 1 == 1) == (value(q,N as int)%2 == 1), 0 <= value(q,N as int),
        value(q,N as int)%5 == (value(q,N as int)%10)%5,
{
    bounded(q,N as int);
    even_above(q,N as int);
    let x = q[0];
    assert((x & 1 == 1) == (x%2 == 1)) by(bit_vector);
}

proof fn even_above<const N: usize>(q: [u64; N], n: int)
    requires 1 <= n <= N,
    ensures value(q,n)%2 == q[0]%2,
    decreases n,
{
    single(q);
    if n > 1 {
        even_above(q,n-1);
        let k = unit_residue(n-1);
        let (x,h) = (q[n-1] as int,weight(n-1)/2);
        assert(x*weight(n-1) == 2*(x*h)) by(nonlinear_arith) requires weight(n-1) == 2*h;
    }
}
}
