//! Normalize short coefficients and undo that scaling after Newton division.
use vstd::{
    arithmetic::{
        div_mod::lemma_fundamental_div_mod_converse,
        mul::{lemma_mul_inequality, lemma_mul_strict_inequality},
        power::{lemma_pow_adds, lemma_pow_positive, pow},
    },
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecOrd, SpecSub, int, nat,
        verus,
    },
};

use crate::{
    newton::{input, limit, low},
    term_math::length,
};

verus! {
    pub(super) proof fn pad(a:int,d:nat,x:int)
        requires a > 0, 1 <= d <= 34, length(a,d as int), x == pow(10,(34-d) as nat),
        ensures input(a*x),
    {
        let n = (34-d) as nat;
        lemma_pow_positive(10,n);
        lemma_pow_adds(10,(d-1) as nat,n);
        lemma_pow_adds(10,d,n);
        lemma_mul_inequality(pow(10,(d-1) as nat),a,x);
        lemma_mul_strict_inequality(a,pow(10,d),x);
        reveal(pow);
        assert(pow(10,33) == low()) by(compute_only);
        assert(pow(10,34) == limit()) by(compute_only);
    }

    // a*x*10^s = q*b*y + r. Since x*10^s = y*10^k, the
    // normalized remainder is a multiple of y, even when k is zero.
    pub(super) proof fn cancel(a:int,b:int,da:nat,db:nat,x:int,y:int,s:nat,q:int,r:int)
        requires 1 <= da <= 34, 1 <= db <= 34, 33 <= s <= 34, b > 0,
            x == pow(10,(34-da) as nat), y == pow(10,(34-db) as nat),
            (a*x)*pow(10,s) == q*(b*y)+r, 0 <= r < b*y,
        ensures ({
            let k = (s+db-da) as nat;
            k <= 67 && r%y == 0 && 0 <= r/y < b && a*pow(10,k) == q*b+r/y
        }),
    {
        let k = (s+db-da) as nat;
        lemma_pow_adds(10,(34-da) as nat,s);
        lemma_pow_adds(10,(34-db) as nat,k);
        lemma_pow_positive(10,(34-db) as nat);
        let m = a*pow(10,k);
        assert(r == (m-q*b)*y) by(nonlinear_arith)
            requires (a*x)*pow(10,s) == q*(b*y)+r, x*pow(10,s) == y*pow(10,k), m == a*pow(10,k);
        lemma_fundamental_div_mod_converse(r,y,m-q*b,0);
        assert(0 <= m-q*b < b) by(nonlinear_arith)
            requires y > 0, 0 <= (m-q*b)*y < b*y;
    }
}

verus! {
    pub(super) open spec fn operand(a:u128,d:usize) -> bool {
        a > 0 && 1 <= d <= 34 && length(a as int,d as int)
    }

    pub(super) open spec fn table(p:&[u128;39]) -> bool {
        forall |i:int| 0 <= i <= 38 ==> #[trigger] p[i] == pow(10,i as nat)
    }
}

verus! {
    // With at most four divisor digits, even one extra decimal
    // place fits u128. Select the shift before the only division.
    pub(super) proof fn small(a:int,b:int,da:nat,db:nat,p:int)
        requires 1 <= da <= 34, 1 <= db <= 4, a > 0, b > 0,
            length(a,da as int), length(b,db as int), p == pow(10,(33+db-da) as nat),
        ensures ({
            let m = a*p;
            0 < m && 10*m <= u128::MAX && b*low() <= u128::MAX &&
            b*low() <= (if m < b*low() {10*m} else {m}) < b*limit()
        }),
    {
        let k = (33+db-da) as nat;
        lemma_pow_positive(10,k);
        lemma_pow_adds(10,da,k);
        lemma_pow_adds(10,(da-1) as nat,k);
        lemma_mul_inequality(pow(10,(da-1) as nat),a,p);
        lemma_mul_strict_inequality(a,pow(10,da),p);
        lemma_pow_adds(10,33,(db-1) as nat);
        lemma_pow_adds(10,33,db);
        lemma_pow_adds(10,1,(db-1) as nat);
        vstd::arithmetic::power::lemma_pow1(10);
        vstd::arithmetic::power::lemma_pow_increases(10,db,4);
        reveal(pow);
        assert(pow(10,33) == low()) by(compute_only);
        assert(pow(10,4) == 10000) by(compute_only);
    }

    pub(super) proof fn compact(a:int,b:int,k:nat,m:int,extra:bool)
        requires m == a*pow(10,k), 0 < b,
            b*low() <= (if extra {10*m} else {m}) < b*limit(),
        ensures ({
            let n = if extra {10*m} else {m};
            n == a*pow(10,if extra {k+1} else {k}) && input(n/b) && n == (n/b)*b+n%b
        }),
    {
        let n = if extra {10*m} else {m};
        if extra {
            lemma_pow_adds(10,k,1);
            vstd::arithmetic::power::lemma_pow1(10);
            vstd::arithmetic::mul::lemma_mul_is_associative(a,pow(10,k),10);
        }
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod(n,b);
        crate::newton::digits(n,b,n/b,n%b);
    }
}

use crate::{
    Rounding, Status, Value, contract,
    encoding::{Decoded, Format},
    newton, quotient_math, reciprocal, term_math,
};

verus! {
    // The same production result is consumed by both BID and DPD.
    // The wide value fixes which preferred exponent is observable.
    pub(super) fn compare(f:Format,a:Decoded,b:Decoded,da:usize,db:usize,
                          powers:&[u128;39],mode:Rounding)
        -> (out:(Value,Option<(Decoded,Status)>,usize))
        requires contract::format(f), f.p == 34, operand(a.coeff,da), operand(b.coeff,db),
            term_math::operand(a), term_math::operand(b), table(powers),
        ensures ({
            let k = out.2;
            let e = a.exp-b.exp-k;
            let exact = a.coeff as int*pow(10,k as nat)%(b.coeff as int) == 0;
            let z = out.1;
            33+db <= k+da <= 34+db &&
            quotient_math::quotient(a,b,out.0) && contract::round_input(f,out.0) &&
            z.is_some() == (if exact { 1-f.emax <= out.0.e <= contract::top(f) }
                            else { contract::bottom(f) <= e < contract::top(f) }) &&
            (z.is_some() ==> contract::round_result(f,out.0,mode,z.unwrap()))
        }),
    {
        let (q,r,k) = reciprocal::scaled_division(a.coeff,b.coeff,da,db,powers);
        proof {
            lemma_fundamental_div_mod_converse(a.coeff as int*pow(10,k as nat),
                                               b.coeff as int,q as int,r as int);
        }
        let (v,z) = newton::compare(f,a,b,(q,r,k),mode);
        (v,z,k)
    }
}
