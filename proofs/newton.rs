//! Error bounds for one Newton refinement in decimal128 division.
//! All inequalities use exact integers. X = 2^108 is the truncation
//! factor, W = 2^128 the word size and S = 2^172 the seed scale.
use vstd::{
    arithmetic::div_mod::{lemma_fundamental_div_mod, lemma_fundamental_div_mod_converse},
    prelude::{
        SpecAdd, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecOrd, SpecSub, int, verus,
    },
};

use crate::reciprocal_math::{double, word};

verus! {
    pub(super) open spec fn low() -> int { 1000000000000000000000000000000000int }
    pub(super) open spec fn limit() -> int { 10000000000000000000000000000000000int }
    pub(super) open spec fn x() -> int { 324518553658426726783156020576256int }
    pub(super) open spec fn scale() -> int { x()*word() }
    // Seed residual below 2^114, refined residual below 2^121.
    pub(super) open spec fn seed_bound() -> int { 64*x() }
    pub(super) open spec fn refined_bound() -> int { 8192*x() }
    pub(super) open spec fn input(a:int) -> bool { low() <= a < limit() }

    // Rounding up b costs less than 2^50. The division discards a
    // remainder below h. Each contribution is below 2^113.
    pub(super) proof fn seed_error(b:int,h:int,s:int)
        requires input(b), h == (b-1)/1125899906842624 + 1, s == (16384*x())/h,
        ensures 0 <= s < 9223372036854775808, 0 <= scale()-s*b < seed_bound(),
            scale()%double() == 0,
    {
        let t = 1125899906842624int;
        let p = 16384*x();
        lemma_fundamental_div_mod(b-1,t);
        assert(576460752303423488 < h < 9223372036854775808);
        lemma_fundamental_div_mod(p,h);
        assert(0 <= s < 9223372036854775808) by(nonlinear_arith)
            requires 576460752303423488 < h, 0 < h*s <= 16384*x();
        let u = p%h;
        let v = h*t-b;
        assert(0 <= s*v < 32*x()) by(nonlinear_arith)
            requires 0 <= s < 9223372036854775808, 0 <= v < 1125899906842624;
        assert(scale()-s*b == t*u+s*v) by(nonlinear_arith)
            requires p == h*s+u, v == h*t-b, scale() == t*p;
        lemma_fundamental_div_mod_converse(scale(),double(),17592186044416,0);
    }

    // For E = S-s*b, c = s*2^64 + floor(s*E/X),
    // X*(W*X-c*b) = E^2 + b*(s*E mod X).
    pub(super) proof fn refine(b:int,s:int,e:int)
        requires input(b), 0 <= s < 9223372036854775808, e == scale()-s*b, 0 <= e < seed_bound(),
        ensures 0 <= s*e/x() < word()*32, 0 <= s*word()+s*e/x() < double(),
            0 <= double()*x()-(s*word()+s*e/x())*b < refined_bound(),
    {
        let t = x();
        let u = s*e%t;
        let f = s*e/t;
        let c = s*word()+f;
        lemma_fundamental_div_mod(s*e,t);
        assert(0 <= s*e < scale()*32) by(nonlinear_arith)
            requires 0 <= s < 9223372036854775808, 0 <= e < seed_bound();
        assert(0 <= e*e < seed_bound()*seed_bound()) by(nonlinear_arith) requires 0 <= e < seed_bound();
        assert(0 <= b*u < seed_bound()*seed_bound()) by(nonlinear_arith)
            requires 0 < b < 4096*x(), 0 <= u < x();
        let r = scale();
        let w = word();
        let z = double()*t;
        assert(t*(z-c*b) == t*z-(t*c)*b) by(nonlinear_arith);
        assert(t*c == s*r+s*e-u) by(nonlinear_arith)
            requires s*e == t*f+u, c == s*w+f, r == t*w;
        assert(r*r-(s*r+s*e-u)*b == e*e+b*u) by(nonlinear_arith)
            requires e == r-s*b;
        assert(t*(z-c*b) == e*e+b*u);
    }

    // The shifted dividend truncation and reciprocal error each cost
    // less than half a quotient unit. The last floor costs less than one.
    pub(super) proof fn estimate(m:int,b:int,n:int,c:int,q:int)
        requires input(b), low()*b <= m < limit()*b, n == m/x(),
            0 <= double()*x()-c*b < refined_bound(), q == n*c/double(),
        ensures 0 <= m-q*b < 2*b, q < limit(),
    {
        let t = x();
        let w = double();
        let u = m%t;
        let v = w*t-c*b;
        let r = n*c%w;
        lemma_fundamental_div_mod(m,t);
        lemma_fundamental_div_mod(n*c,w);
        assert(0 <= n*v <= n*refined_bound()) by(nonlinear_arith)
            requires 0 <= n, 0 <= v < refined_bound();
        // n*X <= m < b*10^34 and 2*8192*10^34 < W.
        assert(2*(n*v) < w*b);
        assert(2*u < b);
        assert(0 <= r*b < w*b) by(nonlinear_arith) requires 0 <= r < w, b>0;
        assert(w*(m-q*b) == w*u+n*v+r*b) by(nonlinear_arith)
            requires m == n*t+u, n*c == w*q+r, v == w*t-c*b;
        assert(0 <= m-q*b < 2*b) by(nonlinear_arith)
            requires 0 < w, 0 <= w*(m-q*b) < 2*(w*b);
        assert(q < limit()) by(nonlinear_arith) requires b>0, q*b < limit()*b;
    }
}

use vstd::{arithmetic::power::pow, prelude::nat};
verus! {
    // Either shift normalizes m/b to 34 digits before any truncation.
    pub(super) proof fn normalize(a:int,b:int,k:usize,f:int)
        requires input(a), input(b),
            if a < b { k == 34 && f == limit() } else { k == 33 && f == low() },
        ensures f == pow(10,k as nat), low()*b <= a*f < limit()*b, a*f/x() < double(),
    {
        reveal(pow);
        assert(pow(10,33) == low()) by(compute_only);
        assert(pow(10,34) == limit()) by(compute_only);
        if a < b {
            assert(a*f == a*limit());
        } else {
            assert(a*f == a*low());
        }
        lemma_fundamental_div_mod(a*f,x());
    }

    pub(super) proof fn digits(m:int,b:int,q:int,r:int)
        requires b > 0, low()*b <= m < limit()*b, 0 <= r < 2*b, r == m-q*b,
        ensures if r >= b { input(q+1) } else { input(q) },
    {
        let y = if r >= b { q+1 } else { q };
        assert(y*b <= m < y*b+b) by(nonlinear_arith)
            requires r == m-q*b, 0 <= r < 2*b, y == if r >= b { q+1 } else { q };
        assert(low() <= y < limit()) by(nonlinear_arith)
            requires 0 < b, low()*b <= m < limit()*b, y*b <= m < y*b+b;
    }
}

use vstd::arithmetic::power::{lemma_pow_adds, lemma_pow_positive};

use crate::{
    Rounding, Status, Value, contract,
    encoding::{Decoded, Format},
    fast_math, quotient_math,
    reciprocal::full_division,
    term_math,
};

verus! {
    // Extend a proper remainder by g decimal places. The resulting
    // integer and sticky bit are the inputs to the wide rounding rule.
    proof fn extend(a:int,b:int,k:nat,q:int,r:int,g:nat)
        requires 0 < b, 0 <= r < b, a*pow(10,k) == q*b+r,
        ensures ({
            let m = a*pow(10,k+g);
            let t = pow(10,g);
            m/b == q*t+(r*t)/b && m%b == (r*t)%b
        }),
    {
        let d = pow(10,k);
        let t = pow(10,g);
        lemma_pow_adds(10,k,g);
        lemma_fundamental_div_mod(r*t,b);
        assert(a*(d*t) == b*(q*t+(r*t)/b)+(r*t)%b) by(nonlinear_arith)
            requires a*d == q*b+r, r*t == b*((r*t)/b)+(r*t)%b;
        lemma_fundamental_div_mod_converse(a*(d*t),b,q*t+(r*t)/b,(r*t)%b);
    }

    // The wide quotient must retain at least one further position
    // when the shortcut's remainder is nonzero. A shorter exact
    // quotient would make the shortcut exact as well.
    proof fn extra(a:int,b:int,k:nat,q:int,r:int,j:nat)
        requires 0 < a, 0 < b, 0 < r < b, a*pow(10,k) == q*b+r, q < limit(),
            a*pow(10,j)%b != 0 ==> a*pow(10,j)/b >= limit(),
        ensures k < j,
    {
        if j <= k {
            let m = a*pow(10,k);
            let n = a*pow(10,j);
            let g = (k-j) as nat;
            let t = pow(10,g);
            lemma_pow_positive(10,g);
            lemma_pow_positive(10,j);
            assert(n >= 0) by(nonlinear_arith) requires a>0, pow(10,j)>0, n == a*pow(10,j);
            lemma_pow_adds(10,j,g);
            lemma_fundamental_div_mod_converse(m,b,q,r);
            lemma_fundamental_div_mod(n,b);
            assert(m == n*t) by(nonlinear_arith)
                requires n == a*pow(10,j), m == a*(pow(10,j)*t);
            assert(n <= m) by(nonlinear_arith) requires n >= 0, t >= 1, m == n*t;
            vstd::arithmetic::div_mod::lemma_div_is_ordered(n,m,b);
            assert((n/b)*b == b*(n/b)) by(nonlinear_arith);
            extend(a,b,j,n/b,n%b,g);
        }
    }

    pub(super) open spec fn finished(f:Format,a:Decoded,b:Decoded,parts:(u128,u128,usize),
                                    mode:Rounding,z:Option<(Decoded,Status)>) -> bool {
        let (q,r,k) = parts;
        let neg = a.neg != b.neg;
        let preferred = a.exp-b.exp;
        let e = preferred-k;
        if r == 0 {
            crate::preferred::direct(f,neg,preferred as i64,q,k,z)
        } else {
            z.is_some() == (contract::bottom(f) <= e < contract::top(f)) &&
            (z.is_some() ==> fast_math::result(f,neg,e as i64,q,r,b.coeff,mode,z.unwrap()))
        }
    }

    pub(super) open spec fn path(f:Format,a:Decoded,b:Decoded,r:Rounding,
                                   z:Option<(Decoded,Status)>,t:(u128,u128,usize)) -> bool {
        let (q,rem,k) = t;
        k <= 67 && 0 < q < limit() && rem < b.coeff &&
        (rem > 0 ==> input(q as int)) &&
        a.coeff as int*pow(10,k as nat) == q as int*b.coeff+rem &&
        finished(f,a,b,t,r,z)
    }

    // Apply the same agreement theorem to a returned result, without
    // calling the optimized divider a second time.
    pub(super) proof fn agree(f:Format,a:Decoded,b:Decoded,parts:(u128,u128,usize),
                              mode:Rounding,v:Value,z:Option<(Decoded,Status)>)
        requires contract::format(f), f.p == 34, a.coeff > 0, b.coeff > 0,
            term_math::operand(a), term_math::operand(b),
            path(f,a,b,mode,z,parts),
            quotient_math::quotient(a,b,v), term_math::guarded(v,34),
        ensures ({
            let e = a.exp-b.exp-parts.2;
            contract::round_input(f,v) &&
            z.is_some() == (if parts.1 == 0 { 1-f.emax <= v.e <= contract::top(f) }
                            else { contract::bottom(f) <= e < contract::top(f) }) &&
            (z.is_some() ==> contract::round_result(f,v,mode,z.unwrap()))
        }),
    {
        let (q,r,k) = parts;
        term_math::ready(f,v,34);
        if r == 0 {
            crate::preferred::agree(f,a,b,q,k,v,mode,z);
        } else if z.is_some() {
            fast_math::limits();
            let e = (a.exp-b.exp-k) as i64;
            let j = (a.exp-b.exp-v.e) as nat;
            extra(a.coeff as int,b.coeff as int,k as nat,q as int,r as int,j);
            let g = (j-k) as nat;
            extend(a.coeff as int,b.coeff as int,k as nat,q as int,r as int,g);
            fast_math::same_rounding(f,v,e,q,r,b.coeff,mode,z.unwrap(),g);
        }
    }

    // Shorter inputs can also use this result once the scaled divider
    // supplies the Euclidean identity and coefficient bounds.
    pub(super) fn compare(f:Format,a:Decoded,b:Decoded,parts:(u128,u128,usize),mode:Rounding)
        -> (out:(Value,Option<(Decoded,Status)>))
        requires contract::format(f), f.p == 34, a.coeff > 0, b.coeff > 0,
            term_math::operand(a), term_math::operand(b),
            parts.2 <= 67, 0 < parts.0 < limit(), parts.1 < b.coeff,
            parts.1 > 0 ==> input(parts.0 as int),
            a.coeff as int*pow(10,parts.2 as nat) == parts.0 as int*b.coeff+parts.1,
        ensures ({
            let e = a.exp-b.exp-parts.2;
            let z = out.1;
            quotient_math::quotient(a,b,out.0) && contract::round_input(f,out.0) &&
            z.is_some() == (if parts.1 == 0 { 1-f.emax <= out.0.e <= contract::top(f) }
                            else { contract::bottom(f) <= e < contract::top(f) }) &&
            (z.is_some() ==> contract::round_result(f,out.0,mode,z.unwrap()))
        }),
    {
        let v = Value::quotient(a,b,34);
        let z = f.finish_division128(a,b,parts,mode);
        proof { agree(f,a,b,parts,mode,v,z); }
        (v,z)
    }

    // Discharge the input contract for the production Newton divider.
    pub(super) fn full(f:Format,a:Decoded,b:Decoded,mode:Rounding,narrow:bool)
        -> (out:(Value,Option<(Decoded,Status)>))
        requires contract::format(f), f.p == 34, input(a.coeff as int), input(b.coeff as int),
            term_math::operand(a), term_math::operand(b),
        ensures ({
            let k = if a.coeff < b.coeff { 34nat } else { 33nat };
            let e = a.exp-b.exp-k;
            let exact = a.coeff as int*pow(10,k)%(b.coeff as int) == 0;
            let z = out.1;
            quotient_math::quotient(a,b,out.0) && contract::round_input(f,out.0) &&
            z.is_some() == (if exact { 1-f.emax <= out.0.e <= contract::top(f) }
                            else { contract::bottom(f) <= e < contract::top(f) }) &&
            (z.is_some() ==> contract::round_result(f,out.0,mode,z.unwrap()))
        }),
    {
        let (q,r,k) = full_division(a.coeff,b.coeff,narrow);
        proof {
            lemma_fundamental_div_mod_converse(a.coeff as int*pow(10,k as nat),
                                               b.coeff as int,q as int,r as int);
        }
        compare(f,a,b,(q,r,k),mode)
    }
}
