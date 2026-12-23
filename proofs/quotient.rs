//! Normalized two-limb division and decimal guard digits.
use vstd::{
    arithmetic::{
        div_mod::{
            lemma_fundamental_div_mod, lemma_fundamental_div_mod_converse, lemma_multiply_divide_lt,
        },
        power::pow,
    },
    prelude::{
        SpecAdd, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecOrd, SpecSub, int, nat,
        verus,
    },
};

verus! {
    pub(super) open spec fn radix()->int { 18446744073709551616 }

    pub(super) proof fn normalize(c:int,w:int,v:int,s:int)
        requires 0 <= c, c+s <= v, v <= u128::MAX, 0 <= w < radix(), 0 < s < radix(),
        ensures 0 <= w*s <= u128::MAX, 0 <= c + (w*s)/radix() < v,
            (c + (w*s)/radix())*radix() + (w*s)%radix() == c*radix()+w*s,
    {
        let b = radix();
        assert(0 <= w*s < b*b && w*s < b*s)
            by(nonlinear_arith) requires 0 <= w < b, 0 < s < b;
        lemma_multiply_divide_lt(w*s,b,s);
        lemma_fundamental_div_mod(w*s,b);
    }

    pub(super) proof fn append(x:int,q:int,r:int,v:int,s:int,w:int,digit:int,rem:int)
        requires x*s == q*v+r, r*18446744073709551616+w*s == digit*v+rem,
        ensures (x*18446744073709551616+w)*s == (q*18446744073709551616+digit)*v+rem,
    {
        assert((x*18446744073709551616+w)*s == (q*18446744073709551616+digit)*v+rem)
            by(nonlinear_arith)
            requires x*s == q*v+r, r*18446744073709551616+w*s == digit*v+rem;
    }

    pub(super) open spec fn estimate(n:int,l:int,v:int,q:int,h:int)->bool {
        let b = radix();
        h == n - q*(v/b) && n*b+l < (q+1)*v
    }

    pub(super) proof fn start(n:int,l:int,v:int,q:int)
        requires 0 <= n < v, 0 <= l < radix(), radix() <= v <= u128::MAX,
            q == if n/(v/radix()) < radix() { n/(v/radix()) } else { radix()-1 },
        ensures 0 <= q*(v/radix()) <= n,
            estimate(n,l,v,q,n-q*(v/radix())),
    {
        let b = radix();
        let u = v/b;
        let z = n/u;
        lemma_fundamental_div_mod(v,b);
        lemma_fundamental_div_mod(n,u);
        assert(0 <= q*u <= n) by(nonlinear_arith)
            requires 0 <= q <= z, 0 < u, z*u <= n;
        assert((z+1)*u == z*u+u) by(nonlinear_arith);
        if q == b-1 {
            assert(n*b+l < (q+1)*v) by(nonlinear_arith)
                requires q == b-1, n < v, 0 <= l < b;
        } else {
            assert(n*b+l < (q+1)*v) by(nonlinear_arith)
                requires n < (q+1)*u, 0 <= l < b, 0 <= q, u*b <= v;
        }
    }

    pub(super) proof fn residual(n:int,l:int,v:int,q:int,h:int)
        requires 0 <= l < radix(), radix() <= v <= u128::MAX, 0 <= q < radix(),
                 estimate(n,l,v,q,h),
        ensures
            0 <= q*(v%radix()) <= u128::MAX,
            n*radix()+l - q*v == h*radix()+l - q*(v%radix()),
            h*radix()+l - q*(v%radix()) < v,
    {
        let b = radix();
        lemma_fundamental_div_mod(v,b);
        let lo = v%b;
        let hi = v/b;
        assert(0 <= q*lo < b*b) by(nonlinear_arith) requires 0 <= q < b, 0 <= lo < b;
        assert(n*b+l-q*v == h*b+l-q*lo) by(nonlinear_arith)
            requires h == n-q*hi, v == b*hi+lo;
        assert(n*b+l-q*v < v) by(nonlinear_arith) requires n*b+l < (q+1)*v;
    }

    pub(super) proof fn reduce(n:int,l:int,v:int,q:int,h:int)
        requires 0 <= l < radix(), radix() <= v <= u128::MAX, 0 <= q < radix(),
            estimate(n,l,v,q,h), h>=0, h*radix()+l < q*(v%radix()),
        ensures q > 0, h+v/radix() <= n, estimate(n,l,v,q-1,h+v/radix()),
    {
        residual(n,l,v,q,h);
        if q == 0 { assert(q*(v%radix()) == 0); }
        let b = radix();
        let hi = v/b;
        assert(h+hi == n-(q-1)*hi && h+hi <= n) by(nonlinear_arith)
            requires q > 0, hi >= 0, h == n-q*hi;
    }

    pub(super) proof fn unscale(x:int,d:int,s:int,q:int,r:int)
        requires d > 0, s > 0, x*s == q*(d*s)+r, 0 <= r < d*s,
        ensures x == q*d + r/s, 0 <= r/s < d, r+s <= d*s,
    {
        assert(r == (x-q*d)*s) by(nonlinear_arith) requires x*s == q*(d*s)+r;
        lemma_fundamental_div_mod_converse(r,s,x-q*d,0);
        assert(x-q*d < d && r+s <= d*s) by(nonlinear_arith)
            requires s>0, (x-q*d)*s == r, r < d*s;
    }
}

verus! {
    pub(super) proof fn factor(d:int)
        requires u64::MAX < d <= u128::MAX,
        ensures ({
            let s = u128::MAX as int / d;
            0 < s <= u64::MAX && d*s <= u128::MAX && 2*(d*s) > u128::MAX
        }),
    {
        lemma_fundamental_div_mod(u128::MAX as int,d);
        lemma_multiply_divide_lt(u128::MAX as int,d,radix());
        vstd::arithmetic::div_mod::lemma_div_non_zero(u128::MAX as int,d);
        vstd::arithmetic::mul::lemma_mul_increases(u128::MAX as int/d,d);
        vstd::arithmetic::mul::lemma_mul_is_commutative(u128::MAX as int/d,d);
    }
}

use vstd::arithmetic::{
    mul::{
        lemma_mul_inequality, lemma_mul_is_associative, lemma_mul_is_commutative,
        lemma_mul_strict_inequality,
    },
    power::{lemma_pow_adds, lemma_pow_increases, lemma_pow_positive, lemma_pow0},
};

use crate::{
    Value,
    encoding::Decoded,
    term_math::{length, mag},
};

verus! {
    pub(super) proof fn guard(a:int,b:int,da:int,db:int,p:nat,k:nat)
        requires 0 < a <= u128::MAX, 0 < b <= u128::MAX,
            length(a,da),length(b,db), 1 <= p <= 84,
            k == (if p+1+db > da {p+1+db-da} else {0int}),
        ensures
            k <= 123, 0 < a*pow(10,k) < pow(10,124),
            pow(10,p) <= (a*pow(10,k))/b,
    {
        reveal(pow);
        assert(pow(10,39) > u128::MAX) by(compute_only);
        if da > 39 { lemma_pow_increases(10,39,(da-1) as nat); }
        if db > 39 { lemma_pow_increases(10,39,(db-1) as nat); }
        lemma_pow_adds(10,da as nat,k);
        lemma_pow_increases(10,da as nat + k,124);
        lemma_pow_positive(10,k);
        lemma_mul_strict_inequality(a,pow(10,da as nat),pow(10,k));
        lemma_mul_inequality(pow(10,(da-1) as nat),a,pow(10,k));
        lemma_pow_adds(10,(da-1) as nat,k);
        lemma_pow_increases(10,db as nat+p,(da-1) as nat+k);
        lemma_pow_positive(10,p);
        lemma_pow_adds(10,db as nat,p);
        lemma_mul_strict_inequality(b,pow(10,db as nat),pow(10,p));
        lemma_mul_is_commutative(b,pow(10,p));
        let m = a*pow(10,k);
        lemma_fundamental_div_mod(m,b);
        if m/b < pow(10,p) {
            assert(b*(m/b)+m%b < b*pow(10,p)) by(nonlinear_arith)
                requires m/b < pow(10,p), 0 <= m%b < b;
        }
        assert(m>0) by(nonlinear_arith) requires m == a*pow(10,k), a > 0, pow(10,k)>0;
    }

    pub(super) proof fn strip(q:int,x:int,n:nat)
        requires q == 10*x,
        ensures q*pow(10,n) == x*pow(10,n+1),
    {
        lemma_pow_adds(10,1,n);
        vstd::arithmetic::power::lemma_pow1(10);
        lemma_mul_is_associative(x,10,pow(10,n));
    }
}

verus! {
    pub(super) open spec fn quotient(a:Decoded,b:Decoded,z:Value)->bool {
        let shift = a.exp-b.exp-z.e;
        let m = a.coeff as int*pow(10,shift as nat);
        let d = b.coeff as int;
        z.neg == (a.neg != b.neg) && 0 <= shift <= 123 &&
        mag(z) == m/d && z.tail == (m%d != 0) &&
        (!z.tail && shift > 0 ==> mag(z)%10 != 0)
    }

    pub(super) proof fn finish(a:int,b:int,k:nat,q:int,tail:bool,x:int,i:nat)
        requires
            0 < b, i <= k, q == (a*pow(10,k))/b, tail == ((a*pow(10,k))%b != 0),
            tail ==> i == 0 && x == q,
            !tail ==> q == x*pow(10,i),
        ensures ({
            let m = a*pow(10,(k-i) as nat);
            x == m/b && tail == (m%b != 0)
        }),
    {
        if !tail {
            let d = pow(10,i);
            let t = pow(10,(k-i) as nat);
            lemma_pow_positive(10,i);
            lemma_pow_adds(10,(k-i) as nat,i);
            lemma_fundamental_div_mod(a*pow(10,k),b);
            assert(a*t == x*b) by(nonlinear_arith)
                requires d>0, a*(t*d) == b*(x*d);
            lemma_fundamental_div_mod_converse(a*t,b,x,0);
        }
    }
}

use core::cmp::Ordering;

use crate::{ConversionError, Rounding, contract};

verus! {
    // Every u128 multiplied by up to 77 powers of ten is inside
    // the verified scaling kernel's 124-digit capacity.
    pub(super) proof fn capacity(a:int,k:nat)
        requires 0 <= a <= u128::MAX, k <= 77,
        ensures a*pow(10,k) < pow(10,124),
    {
        reveal(pow);
        assert(pow(10,39) > u128::MAX) by(compute_only);
        lemma_pow_positive(10,k);
        lemma_mul_strict_inequality(a,pow(10,39),pow(10,k));
        lemma_pow_adds(10,39,k);
        lemma_pow_increases(10,39+k,124);
    }

    pub(super) open spec fn target(a:int,d:int,k:nat,neg:bool,mode:Rounding,
                                   z:Result<u128,ConversionError>)->bool {
        let n = a*pow(10,k);
        let q = n/d;
        let r = n%d;
        let side = if 2*r < d { Ordering::Less }
                   else if 2*r == d { Ordering::Equal } else { Ordering::Greater };
        let inc = r != 0 && contract::increment(mode,neg,q,side);
        contract::fits(q + if inc { 1int } else { 0int }, z)
    }
}
