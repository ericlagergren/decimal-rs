//! Base-2^64 multiply-add and subtract with a possible incoming borrow.
use vstd::{
    array::ArrayAdditionalSpecFns,
    prelude::{SpecAdd, SpecMul, SpecOrd, SpecSub, int, verus},
};

use crate::limb_math::high;

verus! {
    pub(super) open spec fn base(i: int) -> int
        decreases i,
    {
        if i <= 0 { 1 } else { 18446744073709551616 * base(i-1) }
    }

    pub(super) open spec fn low(a: [u64;8], i: int) -> int
        decreases i,
    {
        if 1 <= i <= 8 { low(a,i-1) + base(i-1)*a[i-1] } else { 0 }
    }

    pub(super) proof fn same(a: [u64;8], b: [u64;8], i: int)
        requires 0 <= i <= 8, forall|j:int| 0 <= j < i ==> a[j] == b[j],
        ensures low(a,i) == low(b,i),
        decreases i,
    {
        if i > 0 { same(a,b,i-1); }
    }

    pub(super) open spec fn op(a: int, d: int, b: int, sub: bool, borrow: bool) -> int {
        a*d + (if sub { 0-b } else { b }) - (if borrow { 1int } else { 0int })
    }

    pub(super) open spec fn inv(a:[u64;8], d:u64, b:[u64;8], sub:bool, borrow:bool,
                                q:[u64;8], carry:u64, i:int) -> bool {
        op(low(a,i),d as int,low(b,i),sub,borrow) ==
            low(q,i) + base(i)*(carry as int - if sub {1int} else {0int})
    }

    proof fn extend(a:int,b:int,z:int,x:int,y:int,w:int,d:int,c:int,next:int,p:int,off:int,k:int)
        requires
            a*d+b-k == z+p*(c-off),
            x*d+y+18446744073709551615*off+c == w+18446744073709551616*next,
        ensures
            (a+p*x)*d+(b+p*y)-k == z+p*w + 18446744073709551616*p*(next-off),
    {
        assert((a+p*x)*d+(b+p*y)-k == z+p*w + 18446744073709551616*p*(next-off))
            by(nonlinear_arith)
            requires a*d+b-k == z+p*(c-off),
                     x*d+y+18446744073709551615*off+c == w+18446744073709551616*next;
    }

    pub(super) proof fn advance(a:[u64;8], d:u64, b:[u64;8], sub:bool, borrow:bool,
                                q:[u64;8], carry:u64, i:int, z:[u64;8], next:u64)
        requires
            0 <= i < 8, inv(a,d,b,sub,borrow,q,carry,i),
            forall|j:int| 0 <= j < i ==> q[j] == z[j],
            a[i] as int*d + (if sub { u64::MAX-b[i] } else { b[i] as int }) + carry ==
                z[i] as int + 18446744073709551616*next,
        ensures inv(a,d,b,sub,borrow,z,next,i+1),
    {
        same(q,z,i);
        let k = if borrow {1int} else {0int};
        assert(low(a,i+1) == low(a,i) + base(i)*a[i]);
        assert(low(b,i+1) == low(b,i) + base(i)*b[i]);
        assert(low(z,i+1) == low(z,i) + base(i)*z[i]);
        assert(base(i+1) == 18446744073709551616 * base(i));
        if sub {
            assert(base(i)*(0-b[i]) == 0-base(i)*b[i]) by(nonlinear_arith);
            extend(low(a,i),0-low(b,i),low(z,i),a[i] as int,0-b[i],z[i] as int,
                d as int,carry as int,next as int,base(i),1,k);
        } else {
            extend(low(a,i),low(b,i),low(z,i),a[i] as int,b[i] as int,z[i] as int,
                d as int,carry as int,next as int,base(i),0,k);
        }
        assert(base(i+1)*(next as int - if sub {1int} else {0int}) ==
            18446744073709551616*base(i)*(next as int - if sub {1int} else {0int}));
    }

    pub(super) proof fn product_bound(a:u64,b:u64)
        ensures 0 <= a as int * b <= 340282366920938463426481119284349108225int,
    {
        assert(0 <= a as int * b <= 340282366920938463426481119284349108225int)
            by(nonlinear_arith) requires 0 <= a <= u64::MAX, 0 <= b <= u64::MAX;
    }

    proof fn split(a:[u64;8],i:int)
        requires 0 <= i <= 8,
        ensures high(a,0) == low(a,i)+base(i)*high(a,i), 0 <= low(a,i) < base(i),
        decreases i,
    {
        if i > 0 {
            split(a,i-1);
            let p = base(i-1);
            let x = low(a,i-1);
            let y = high(a,i);
            let w = a[i-1] as int;
            assert(p*(y*18446744073709551616+w) == p*w+18446744073709551616*p*y)
                by(nonlinear_arith);
            assert(0 <= x+p*w < 18446744073709551616*p) by(nonlinear_arith)
                requires 0 <= x < p, 0 <= w < 18446744073709551616;
        }
    }

    pub(super) proof fn finish(a:[u64;8], d:u64, b:[u64;8], sub:bool, borrow:bool,
                               q:[u64;8], carry:u64)
        requires
            inv(a,d,b,sub,borrow,q,carry,8),
            0 <= op(high(a,0),d as int,high(b,0),sub,borrow) < base(8),
        ensures high(q,0) == op(high(a,0),d as int,high(b,0),sub,borrow),
    {
        split(a,8); split(b,8); split(q,8);
        let t = carry as int - if sub {1int} else {0int};
        let x = op(high(a,0),d as int,high(b,0),sub,borrow);
        let p = base(8);
        let y = high(q,0);
        assert(x == y + p*t);
        assert(x == y) by(nonlinear_arith) requires 0 <= x < p, 0 <= y < p, x == y+p*t;
        reveal_with_fuel(base,9);
    }
}

use vstd::{
    arithmetic::power::{lemma_pow_adds, lemma_pow_increases, lemma_pow_positive, pow},
    prelude::nat,
};
verus! {
    pub(super) proof fn capacity()
        ensures pow(10,124) < base(8), pow(10,78) > u128::MAX as int * u128::MAX,
                pow(10,78) < pow(10,124),
    {
        reveal(pow);
        reveal(base);
        assert(pow(10,124) < base(8)) by(compute_only);
        assert(pow(10,78) > u128::MAX as int * u128::MAX) by(compute_only);
        assert(pow(10,78) < pow(10,124)) by(compute_only);
    }

    pub(super) proof fn product(a:int,b:int,x:int,y:int)
        requires 0 <= a <= u128::MAX, 0 <= b <= u128::MAX, b == 18446744073709551616*y+x,
                 0 <= x <= u64::MAX, 0 <= y <= u64::MAX,
        ensures
            0 <= a*y <= u128::MAX as int * u64::MAX,
            0 <= a*b < pow(10,78),
            a*x+(a*y)*18446744073709551616 == a*b,
    {
        capacity();
        assert(0 <= a*y <= u128::MAX as int * u64::MAX && 0 <= a*b <= u128::MAX as int * u128::MAX)
            by(nonlinear_arith) requires 0 <= a <= u128::MAX, 0 <= b <= u128::MAX, 0 <= y <= u64::MAX;
        assert(a*x+(a*y)*18446744073709551616 == a*b)
            by(nonlinear_arith) requires b == 18446744073709551616*y+x;
    }

    pub(super) proof fn grow(m:int,n:nat,k:nat,done:nat)
        requires 0 <= m, done+k <= n, m*pow(10,n) < pow(10,124),
        ensures 0 <= m*pow(10,done)*pow(10,k) < base(8),
                m*pow(10,done)*pow(10,k) == m*pow(10,done+k),
    {
        capacity();
        lemma_pow_adds(10,done,k);
        lemma_pow_positive(10,done+k);
        lemma_pow_increases(10,done+k,n);
        vstd::arithmetic::mul::lemma_mul_is_associative(m,pow(10,done),pow(10,k));
        assert(0 <= m*pow(10,done+k) <= m*pow(10,n))
            by(nonlinear_arith) requires 0 <= m, 0 < pow(10,done+k) <= pow(10,n);
    }
}

verus! {
    pub(super) proof fn order(a:[u64;8],b:[u64;8],i:int)
        requires 0 <= i < 8, high(a,i) != high(b,i),
        ensures (high(a,0) > high(b,0)) == (high(a,i) > high(b,i)),
        decreases i,
    {
        if i > 0 { order(a,b,i-1); }
    }
}
