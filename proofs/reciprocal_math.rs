//! Proof of the one-correction bound for both reciprocal widths.
use vstd::{
    arithmetic::{
        div_mod::{
            lemma_fundamental_div_mod, lemma_fundamental_div_mod_converse, lemma_sub_mod_noop,
        },
        mul::lemma_mul_strict_inequality,
    },
    prelude::{
        SpecAdd, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecNeg, SpecOrd, SpecSub, int,
        verus,
    },
};

verus! {
    pub(super) open spec fn word() -> int { 18446744073709551616int }
    pub(super) open spec fn double() -> int { 340282366920938463463374607431768211456int }

    // x is the shift factor and c the multiplier. The table certificate
    // checks the two inequalities for c directly, without long division.
    pub(super) open spec fn valid(d:int,x:int,c:int,b:int) -> bool {
        0 < x && 0 < d < 2*x && 2*d < b && 500*x <= 499*d &&
        0 <= c < b && c*d <= b*x < c*d+d
    }

    pub(super) proof fn shifted(m:int,d:int,x:int,l:int,b:int)
        requires 0 <= m < d*l, 0 < d < 2*x, 1000*l < b, 0 < l,
        ensures 0 <= m/x < 2*l, 500*(m/x) < b,
    {
        lemma_mul_strict_inequality(d,2*x,l);
        assert(d*l < x*(2*l)) by(nonlinear_arith) requires d*l < 2*x*l;
        vstd::arithmetic::div_mod::lemma_multiply_divide_lt(m,x,2*l);
        vstd::arithmetic::div_mod::lemma_div_pos_is_pos(m,x);
    }

    // Bound the two truncation errors together, in integer units of b*d.
    proof fn errors(b:int,d:int,x:int,n:int,u:int,v:int,w:int)
        requires b>0, d>0, 0 <= u < x, 0 <= v < d, 0 <= w < b,
            500*x <= 499*d, 0 <= 500*n < b,
        ensures 0 <= b*u+n*v+w*d < 2*b*d,
    {
        assert(0 <= 500*(b*u) <= 499*(b*d)) by(nonlinear_arith)
            requires b>0, 0 <= 500*u <= 499*d;
        assert(0 <= 500*(n*v) < b*d) by(nonlinear_arith)
            requires 0 <= 500*n < b, 0 <= v < d;
        assert(0 <= w*d < b*d) by(nonlinear_arith) requires 0 <= w < b, d>0;
        assert(2*b*d == 2*(b*d)) by(nonlinear_arith);
    }

    pub(super) proof fn estimate(m:int,d:int,x:int,b:int,c:int,n:int,q:int)
        requires valid(d,x,c,b), 0 <= m, n == m/x, 0 <= 500*n < b, q == n*c/b,
        ensures 0 <= m-q*d < 2*d, 0 <= q <= n,
    {
        lemma_fundamental_div_mod(m,x);
        lemma_fundamental_div_mod(n*c,b);
        let u = m%x;
        let v = b*x-c*d;
        let w = n*c%b;
        errors(b,d,x,n,u,v,w);
        assert(b*(m-q*d) == b*u+n*v+w*d) by(nonlinear_arith)
            requires m == x*n+u, v == b*x-c*d, n*c == b*q+w;
        assert(0 <= m-q*d < 2*d) by(nonlinear_arith)
            requires b>0, 0 <= b*(m-q*d) < 2*b*d;
        assert(0 <= q <= n) by(nonlinear_arith)
            requires n>=0, 0 <= c < b, 0 <= w < b, n*c == b*q+w;
    }

    // The low-word subtraction can wrap even when the residual fits.
    pub(super) proof fn residual(m:int,p:int,b:int)
        requires 0 <= m-p < b,
        ensures m-p == if m%b < p%b {m%b-p%b+b} else {m%b-p%b},
    {
        lemma_sub_mod_noop(m,p,b);
        let z = m%b-p%b;
        if z < 0 {
            lemma_fundamental_div_mod_converse(z,b,-1,z+b);
        } else {
            lemma_fundamental_div_mod_converse(z,b,0,z);
        }
        lemma_fundamental_div_mod_converse(m-p,b,0,m-p);
    }

    pub(super) proof fn correct(m:int,d:int,q:int,r:int)
        requires r == m-q*d, 0 <= r < 2*d,
        ensures m == (q+1)*d+(r-d),
    {
        assert(m == (q+1)*d+(r-d)) by(nonlinear_arith) requires r == m-q*d;
    }
}

use vstd::{
    arithmetic::power2::{lemma_pow2_adds, lemma_pow2_pos, pow2},
    bits::{lemma_u128_shl_is_mul, lemma_u128_shr_is_div, lemma_unsigned_int_max_is_pow2_minus_1},
    prelude::{SpecShl, SpecShr, nat},
};

verus! {
    pub(super) proof fn high(a:u128)
        ensures (a >> 64) == a as int / word(),
    {
        lemma_unsigned_int_max_is_pow2_minus_1();
        lemma_u128_shr_is_div(a,64);
    }

    pub(super) proof fn shift(a:u128,k:usize)
        requires k < 128,
        ensures (a >> k) == a as int / (pow2(k as nat) as int),
    {
        lemma_u128_shr_is_div(a,k as u128);
    }

    // The common first shift is safe even for the larger divisor.
    pub(super) proof fn full_shift(lo:u128,hi:u128,k:usize)
        requires k == 109 || k == 112,
            500*((hi*double()+lo) / (pow2(k as nat) as int)) < double(),
        ensures ({
            let h = (lo >> 109) + (hi << 19);
            let q = (hi*double()+lo) / (pow2(k as nat) as int);
            0 <= h < double() && (if k == 112 { h / (pow2(3) as int) } else { h }) == q
        }),
    {
        reveal(vstd::arithmetic::power::pow);
        assert(pow2(109) == 649037107316853453566312041152512nat) by(compute_only);
        assert(pow2(112) == 5192296858534827628530496329220096nat) by(compute_only);
        assert(pow2(3) == 8nat) by(compute_only);
        let m = hi*double()+lo;
        let x = pow2(109) as int;
        vstd::arithmetic::div_mod::lemma_div_pos_is_pos(m,x);
        if k == 112 {
            vstd::arithmetic::div_mod::lemma_div_denominator(m,x,8);
            lemma_fundamental_div_mod(m/x,8);
        }
        join(lo,hi,109);
    }

    pub(super) proof fn join(lo:u128,hi:u128,k:usize)
        requires 0 < k < 128,
            (hi*double()+lo) / (pow2(k as nat) as int) < double(),
        ensures (lo >> k) + (hi << (128-k)) ==
            (hi*double()+lo) / (pow2(k as nat) as int),
    {
        lemma_unsigned_int_max_is_pow2_minus_1();
        lemma_pow2_adds(k as nat,(128-k) as nat);
        lemma_pow2_pos(k as nat);
        lemma_pow2_pos((128-k) as nat);
        let x = pow2(k as nat) as int;
        let y = pow2((128-k) as nat) as int;
        let m = hi*double()+lo;
        lemma_fundamental_div_mod(lo as int,x);
        assert(m == x*(hi*y+lo as int/x)+lo as int%x) by(nonlinear_arith)
            requires m == hi*double()+lo, x*y == double(), lo == x*(lo as int/x)+lo as int%x;
        lemma_fundamental_div_mod_converse(m,x,hi*y+lo as int/x,lo as int%x);
        vstd::arithmetic::div_mod::lemma_div_pos_is_pos(lo as int,x);
        lemma_u128_shl_is_mul(hi,(128-k) as u128);
        shift(lo,k);
    }

    pub(super) proof fn product(a:int,b:int)
        requires 0 <= a < word(), 0 <= b < word(),
        ensures 0 <= a*b <= 340282366920938463426481119284349108225int,
    {
        assert(0 <= a*b <= 340282366920938463426481119284349108225int)
            by(nonlinear_arith) requires 0 <= a <= u64::MAX, 0 <= b <= u64::MAX;
    }

    // Keep the solver's polynomial identity independent of div and mod.
    proof fn expand(w:int,ah:int,al:int,bh:int,bl:int)
        ensures (w*ah+al)*(w*bh+bl) == al*bl + (ah*bl+al*bh)*w + ah*bh*(w*w),
    {
        let y = w*bh+bl;
        assert((w*ah+al)*y == (ah*y)*w+al*y) by(nonlinear_arith);
        assert(ah*(w*bh+bl) == (ah*bh)*w+ah*bl) by(nonlinear_arith);
        assert(al*(w*bh+bl) == (al*bh)*w+al*bl) by(nonlinear_arith);
        assert((ah*bh*w+ah*bl)*w == ah*bh*(w*w)+(ah*bl)*w) by(nonlinear_arith);
        assert((ah*bl+al*bh)*w == (ah*bl)*w+(al*bh)*w) by(nonlinear_arith);
    }

    pub(super) proof fn columns(a:int,b:int,ll:int,mid1:int,mid2:int)
        requires
            ll == (a%word())*(b%word()),
            mid1 == (a/word())*(b%word()) + ll/word(),
            mid2 == (a%word())*(b/word()) + mid1%word(),
        ensures a*b == ll%word() + (mid2%word())*word()
            + ((a/word())*(b/word()) + mid1/word() + mid2/word())*double(),
    {
        let w = word();
        lemma_fundamental_div_mod(a,w);
        lemma_fundamental_div_mod(b,w);
        lemma_fundamental_div_mod(ll,w);
        lemma_fundamental_div_mod(mid1,w);
        lemma_fundamental_div_mod(mid2,w);
        expand(w,a/w,a%w,b/w,b%w);
    }
}

use vstd::array::ArrayAdditionalSpecFns;

verus! {
    pub(super) open spec fn value(m:[u64;4]) -> int {
        m[0] + word()*m[1] + double()*(m[2] + word()*m[3])
    }
}

use vstd::arithmetic::power::{lemma_pow_adds, lemma_pow1, pow};

use crate::{
    Rounding, Status, Value, contract,
    encoding::{Decoded, Format},
    fast_math,
    reciprocal::{Reciprocal, split_words, split64},
    term_math::mag,
};

verus! {
    // Feed the real reducers to the real shortcut. Selection of the
    // decimal cut and lookup of its certificate are outside this harness.
    pub(super) fn reduce(f:Format,v:Value,t:Reciprocal,k:usize,m:[u64;4],small:bool,r:Rounding)
        -> (z:Option<(Decoded,Status)>)
        requires
            contract::round_input(f,v), !v.tail, mag(v) == value(m), mag(v) > 0,
            0 < k <= 34, v.m.digits == f.p+k,
            t.divisor == pow(10,k as nat), 0 < t.shift < 128,
            if small {
                f.p <= 16 && k <= 18 && valid(t.divisor as int,pow2(t.shift as nat) as int,
                                               t.multiplier as int/word(),word())
            } else {
                valid(t.divisor as int,pow2(t.shift as nat) as int,t.multiplier as int,double())
            },
        ensures
            z.is_some() == (contract::bottom(f) <= v.e+k < contract::top(f)),
            z.is_some() ==> contract::round_result(f,v,r,z.unwrap()),
    {
        let d = t.divisor;
        proof {
            fast_math::limits();
            let p = f.p as nat;
            lemma_pow_adds(10,k as nat,p);
            lemma_pow_adds(10,k as nat,(p-1) as nat);
            lemma_pow1(10);
            lemma_pow_adds(10,(p-1) as nat,1);
            if small {
                assert(mag(v) < d as int*10000000000000000) by(nonlinear_arith)
                    requires mag(v) < d*pow(10,p), d>0, pow(10,p) <= 10000000000000000;
            } else {
                assert(mag(v) < d as int*10000000000000000000000000000000000int) by(nonlinear_arith)
                    requires mag(v) < d*pow(10,p), d>0, pow(10,p) <= 10000000000000000000000000000000000int;
            }
        }
        let (q,rem) = if small {
            let [a,b,_,_] = m;
            let x = a as u128 + b as u128*18446744073709551616u128;
            proof { assert(x == mag(v)); }
            let (q,rem) = split64(x,t);
            (q as u128,rem as u128)
        } else {
            split_words(m,t)
        };
        proof {
            let low = pow(10,(f.p-1) as nat);
            let limit = pow(10,f.p as nat);
            assert(low <= q < limit) by(nonlinear_arith)
                requires d*low <= mag(v) < d*limit, mag(v) == q*d+rem, 0 <= rem < d;
        }
        let e = v.e + k as i64;
        let z = f.round_reduced(v.neg,e,q,rem,d,r);
        proof {
            if z.is_some() {
                lemma_fundamental_div_mod_converse(rem as int*d,d as int,rem as int,0);
                fast_math::same_rounding(f,v,e,q,rem,d,r,z.unwrap(),k as nat);
            }
        }
        z
    }
}
