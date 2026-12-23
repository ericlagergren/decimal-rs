//! Interpret little-endian limbs as an unbounded integer.
use core::cmp::Ordering;

use vstd::{
    arithmetic::{
        div_mod::{lemma_fundamental_div_mod, lemma_fundamental_div_mod_converse},
        power::{lemma_pow_adds, lemma_pow_increases, lemma_pow_positive, lemma_pow1, pow},
    },
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecOrd, SpecSub, int, nat,
        verus,
    },
};

verus! {
    // Interpret limbs i through 7 as a base-2^64 integer.
    pub(super) open spec fn high(a: [u64; 8], i: int) -> int
        decreases 8 - i,
    {
        if 0 <= i < 8 {
            high(a, i + 1) * 18446744073709551616 + a[i] as int
        } else {
            0
        }
    }

    pub(super) proof fn unchanged(a: [u64; 8], b: [u64; 8], i: int)
        requires
            0 <= i <= 8,
            forall|j: int| i <= j < 8 ==> a[j] == b[j],
        ensures high(a, i) == high(b, i),
        decreases 8 - i,
    {
        if i < 8 { unchanged(a, b, i+1); }
    }

    // Extend the long division identity by one limb.
    pub(super) proof fn append(x: int, q: int, r: int, d: int, word: int, digit: int, rem: int)
        requires x == q*d+r, r*18446744073709551616+word == digit*d+rem,
        ensures x*18446744073709551616+word == (q*18446744073709551616+digit)*d+rem,
    {
        assert(x*18446744073709551616+word == (q*18446744073709551616+digit)*d+rem)
            by(nonlinear_arith)
            requires x == q*d+r, r*18446744073709551616+word == digit*d+rem;
    }
}

verus! {
    pub(super) open spec fn prefix(m: int, tail: bool, n: nat, q: int, sticky: bool) -> bool {
        let d = pow(10, n);
        q == m / d && sticky == (tail || m % d != 0)
    }

    pub(super) open spec fn cut(m: int, tail: bool, n: nat, q: int, lost: bool, half: Ordering) -> bool {
        let d = pow(10, n);
        let twice = 2 * (m % d);
        prefix(m, tail, n, q, lost) &&
        half == (if twice < d { Ordering::Less }
                 else if twice == d && !tail { Ordering::Equal }
                 else { Ordering::Greater })
    }

    pub(super) proof fn identity(m: int, tail: bool)
        ensures cut(m,tail,0,m,tail,Ordering::Less),
    {
        vstd::arithmetic::power::lemma_pow0(10);
        assert(m % 1 == 0);
    }

    pub(super) proof fn divisor(k: nat)
        requires 1 <= k <= 38,
        ensures pow(10,k) % 2 == 0, k <= 19 ==> pow(10,k) <= u64::MAX,
    {
        lemma_pow_adds(10, (k-1) as nat, 1);
        lemma_pow1(10);
        if k <= 19 {
            lemma_pow_increases(10, k, 19);
            reveal(pow);
            assert(pow(10,19) == 10000000000000000000int) by(compute_only);
        }
    }

    // A lower block can only break an exact tie in the most recent block.
    proof fn residual(a: int, b: int, x: int, y: int)
        requires a > 0, b > 0, b % 2 == 0, 0 <= x < a, 0 <= y < b,
        ensures
            0 <= y*a+x < a*b,
            (y*a+x == 0) == (y == 0 && x == 0),
            (2*(y*a+x) < a*b) == (2*y < b),
            (2*(y*a+x) == a*b) == (2*y == b && x == 0),
    {
        if 2*y < b {
            assert(2*y+2 <= b);
            assert(2*(y*a+x) < a*b) by(nonlinear_arith)
                requires a > 0, x < a, 2*y+2 <= b;
        } else {
            assert(2*(y*a+x) >= a*b && (2*(y*a+x) == a*b) == (2*y == b && x == 0))
                by(nonlinear_arith) requires a > 0, 0 <= x, 2*y >= b;
        }
        assert(0 <= y*a+x < a*b && (y*a+x == 0) == (y == 0 && x == 0))
            by(nonlinear_arith) requires a > 0, 0 <= x < a, 0 <= y < b;
    }

    // If the old remainder is x modulo a and the new block is r modulo b,
    // the combined remainder is r*a + x modulo a*b.
    pub(super) proof fn extend(m: int, tail: bool, n: nat, k: nat, q: int, r: int, sticky: bool)
        requires
            1 <= k <= 19, 0 <= r < pow(10,k),
            prefix(m, tail, n, q*pow(10,k)+r, sticky),
        ensures
            prefix(m, tail, n+k, q, sticky || r != 0),
            (2*(m % pow(10,n+k)) < pow(10,n+k)) == (2*r < pow(10,k)),
            (2*(m % pow(10,n+k)) == pow(10,n+k) && !tail) ==
                (2*r == pow(10,k) && !sticky),
    {
        let a = pow(10,n);
        let b = pow(10,k);
        let x = m % a;
        divisor(k);
        lemma_pow_positive(10,n);
        lemma_pow_positive(10,k);
        lemma_pow_positive(10,n+k);
        lemma_pow_adds(10,n,k);
        lemma_fundamental_div_mod(m,a);
        residual(a,b,x,r);
        assert(m == q*(a*b)+(r*a+x)) by(nonlinear_arith)
            requires m == a*(q*b+r)+x;
        lemma_fundamental_div_mod_converse(m,a*b,q,r*a+x);
    }
}

verus! {
    pub(super) proof fn bounds(a: [u64; 8])
        ensures
            0 <= high(a,0),
            (high(a,0) <= u128::MAX) ==
                (a[2] == 0 && a[3] == 0 && a[4] == 0 && a[5] == 0 && a[6] == 0 && a[7] == 0),
            high(a,0) <= u128::MAX ==> high(a,0) == a[1] as int * 18446744073709551616 + a[0],
    {
        reveal_with_fuel(high, 9);
    }

    pub(super) proof fn beyond(a: [u64; 8], n: nat)
        requires n > 154,
        ensures high(a,0) / pow(10,n) == 0, high(a,0) % pow(10,n) == high(a,0),
                2 * high(a,0) < pow(10,n),
    {
        bounds(a);
        lemma_pow_increases(10,155,n);
        reveal(pow);
        reveal_with_fuel(high, 9);
        assert(2 * pow(18446744073709551616,8) < pow(10,155)) by(compute_only);
        reveal_with_fuel(pow,9);
        lemma_fundamental_div_mod_converse(high(a,0), pow(10,n), 0, high(a,0));
    }
}
