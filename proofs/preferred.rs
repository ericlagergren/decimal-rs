//! Preferred exponents for exact decimal128 quotients.
use vstd::{
    arithmetic::{
        div_mod::{lemma_fundamental_div_mod, lemma_fundamental_div_mod_converse},
        power::{lemma_pow_adds, lemma_pow_positive, pow},
    },
    prelude::{
        SpecAdd, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecOrd, SpecSub, int, nat,
        verus,
    },
};

use crate::newton::limit;

verus! {
    // At entry to a step of size n, removing 2n places is impossible.
    pub(super) open spec fn stopped(q:int,k:nat,n:nat) -> bool {
        k < n || q % pow(10,n) != 0
    }

    pub(super) proof fn start(q:int,k:nat)
        requires 0 < q < limit(),
        ensures stopped(q,k,64),
    {
        reveal(pow);
        assert(pow(10,64) > limit()) by(compute_only);
        lemma_fundamental_div_mod_converse(q,pow(10,64),0,q);
    }

    // If another n places could be removed, the previous bound
    // would have allowed 2n. Preserve the original scaled value.
    pub(super) proof fn remove(a:int,h:nat,q:int,k:nat,n:nat)
        requires 0 < q < limit(), n <= k <= h, stopped(q,k,n+n),
            q%pow(10,n) == 0, a == q*pow(10,(h-k) as nat),
        ensures ({
            let x = q/pow(10,n);
            0 < x <= q && stopped(x,(k-n) as nat,n)
                && a == x*pow(10,(h-k+n) as nat)
        }),
    {
        let d = pow(10,n);
        let x = q/d;
        lemma_pow_positive(10,n);
        lemma_fundamental_div_mod(q,d);
        assert(0 < x <= q) by(nonlinear_arith) requires 0 < q, q == x*d, d >= 1;
        lemma_pow_adds(10,n,(h-k) as nat);
        vstd::arithmetic::mul::lemma_mul_is_associative(x,d,pow(10,(h-k) as nat));
        if k >= n+n && x%d == 0 {
            lemma_fundamental_div_mod(x,d);
            lemma_pow_adds(10,n,n);
            assert(q == (d*d)*(x/d)) by(nonlinear_arith)
                requires q == x*d, x == d*(x/d);
            lemma_pow_positive(10,n+n);
            assert(q == (x/d)*pow(10,n+n)) by(nonlinear_arith)
                requires q == (d*d)*(x/d), pow(10,n+n) == d*d;
            lemma_fundamental_div_mod_converse(q,pow(10,n+n),x/d,0);
        }
    }
}

use crate::{Kind, Status, dispatch, encoding::Decoded};

verus! {
    pub(super) open spec fn trimmed(q:u128,k:usize,x:int,j:nat) -> bool {
        0 < x <= q && j <= k && q == x*pow(10,(k-j) as nat) && (j > 0 ==> x%10 != 0)
    }

    pub(super) open spec fn outcome(neg:bool,e:int,x:int,j:nat,z:Option<(Decoded,Status)>) -> bool {
        z.is_some() == (dispatch::least() <= e-j <= dispatch::top()) &&
        (z.is_some() ==> {
            let (w,s) = z.unwrap();
            w.kind == Kind::Finite && w.neg == neg && w.coeff == x && w.exp == e-j && s.0 == 0
        })
    }

    pub(super) open spec fn direct(neg:bool,e:i64,q:u128,k:usize,
                                   z:Option<(Decoded,Status)>) -> bool {
        exists |x:int,j:nat| #[trigger] trimmed(q,k,x,j) && outcome(neg,e as int,x,j,z)
    }

    // If i is smaller, its quotient cannot already carry a guard
    // digit when the later quotient fits. It must be exact, so the
    // later quotient would still have a removable zero.
    proof fn shortest(a:int,b:int,i:nat,j:nat)
        requires a > 0, b > 0,
            ({
                let m = a*pow(10,i);
                m%b != 0 ==> m/b >= limit() && a*pow(10,j)/b < limit()
            }),
            ({
                let n = a*pow(10,j);
                (n%b == 0 && j > 0) ==> (n/b)%10 != 0
            }),
        ensures j <= i,
    {
        if i < j {
            let m = a*pow(10,i);
            let n = a*pow(10,j);
            vstd::arithmetic::power::lemma_pow_increases(10,i,j);
            vstd::arithmetic::mul::lemma_mul_inequality(pow(10,i),pow(10,j),a);
            vstd::arithmetic::div_mod::lemma_div_is_ordered(m,n,b);
            assert(m%b == 0);
            let g = (j-i) as nat;
            lemma_fundamental_div_mod(m,b);
            lemma_pow_adds(10,i,g);
            lemma_pow_adds(10,1,(g-1) as nat);
            vstd::arithmetic::power::lemma_pow1(10);
            let t = pow(10,g);
            assert(n == b*((m/b)*t)) by(nonlinear_arith)
                requires n == a*(pow(10,i)*t), a*pow(10,i) == b*(m/b);
            lemma_fundamental_div_mod_converse(n,b,(m/b)*t,0);
            let u = pow(10,(g-1) as nat);
            assert(n/b == 10*((m/b)*u)) by(nonlinear_arith)
                requires n/b == (m/b)*t, t == 10*u;
            lemma_fundamental_div_mod_converse(n/b,10,(m/b)*u,0);
        }
    }
}

use crate::{
    Rounding, Value,
    limb_rounding::{self as rounding, counted, dropped, one},
    newton, quotient_math, term_math,
};

verus! {
    // An exact quotient that needs no range adjustment is not shifted or
    // rounded, and raises no condition.
    proof fn unchanged(v:Value,r:Rounding,z:(Decoded,Status))
        requires term_math::length(term_math::mag(v),v.m.digits as int),
            !v.tail, 0 < term_math::mag(v) < limit(), dispatch::least() <= v.e <= dispatch::top(),
            z.0.kind == Kind::Finite, z.0.neg == v.neg, z.0.coeff == term_math::mag(v),
            z.0.exp == v.e, z.1.0 == 0,
        ensures dispatch::rounds(v,r,z),
    {
        let (m,len) = (term_math::mag(v),v.m.digits as int);
        short(v);
        counted(m,len);
        one();
        newton::powers();
        assert(dropped(34,6144,len,v.e as int) == 0);
        lemma_fundamental_div_mod_converse(m,1,m,0);
        reveal(rounding::outcome);
    }

    // At most 34 digits lie below 10^34.
    proof fn short(v:Value)
        requires term_math::length(term_math::mag(v),v.m.digits as int), term_math::mag(v) < limit(),
        ensures v.m.digits <= 34,
    {
        newton::powers();
        if v.m.digits > 34 {
            vstd::arithmetic::power::lemma_pow_increases(10,34,(v.m.digits-1) as nat);
        }
    }

    pub(super) proof fn agree(a:Decoded,b:Decoded,q:u128,k:usize,v:Value,
                             mode:Rounding,z:Option<(Decoded,Status)>)
        requires a.coeff > 0, b.coeff > 0,
            q < limit(), a.coeff as int*pow(10,k as nat) == q as int*b.coeff,
            quotient_math::quotient(a,b,v), term_math::guarded(v,34),
            direct(a.neg != b.neg,(a.exp-b.exp) as i64,q,k,z),
            term_math::operand(a), term_math::operand(b),
        ensures z.is_some() == dispatch::common(v),
            z.is_some() ==> dispatch::rounds(v,mode,z.unwrap()),
    {
        let (x,j) = choose |x:int,j:nat| #[trigger] trimmed(q,k,x,j) &&
            outcome(a.neg != b.neg,a.exp-b.exp,x,j,z);
        let u = a.coeff as int;
        let d = b.coeff as int;
        lemma_fundamental_div_mod_converse(u*pow(10,k as nat),d,q as int,0);
        quotient_math::finish(u,d,k as nat,q as int,false,x,(k-j) as nat);
        let i = (a.exp-b.exp-v.e) as nat;
        newton::powers();
        shortest(u,d,i,j);
        shortest(u,d,j,i);
        short(v);
        if z.is_some() { unchanged(v,mode,z.unwrap()); }
    }
}
