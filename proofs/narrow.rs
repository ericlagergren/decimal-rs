//! Integer bounds for the 64-bit reciprocal seed used on AArch64.
use vstd::{
    arithmetic::div_mod::{lemma_fundamental_div_mod, lemma_fundamental_div_mod_converse},
    prelude::{
        SpecAdd, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecOrd, SpecSub, int, verus,
    },
};

use crate::{
    newton::{input, scale, seed_bound},
    reciprocal_math::double,
};

verus! {
    pub(super) open spec fn unit() -> int { 1208925819614629174706176int } // 2^80
    pub(super) open spec fn split() -> int { 4503599627370496int } // 2^52
    pub(super) open spec fn divisor() -> int { 4611686018427387904int } // 2^62
    pub(super) open spec fn initial() -> int { unit()*9223372036854775808int }
    pub(super) open spec fn bound() -> int { 12300000000int*unit() }

    // h and s cannot both be large. If h+s were at least C, then
    // h*s >= h*(C-h) >= L*(C-L) > 2^63 for L <= h <= C-L.
    pub(super) proof fn first(b:int,h:int,s:int)
        requires input(b), h == (b-1)/unit()+1, s == 9223372036854775808int/h,
        ensures 0 <= s < 11200000000, 0 <= initial()-s*b < bound(), initial()%double() == 0,
    {
        let t = unit();
        let p = 9223372036854775808int;
        lemma_fundamental_div_mod(b-1,t);
        assert(827000000 <= h <= 8300000000);
        lemma_fundamental_div_mod(p,h);
        assert(0 <= s < 11200000000 && h+s < 12300000000) by(nonlinear_arith)
            requires 827000000 <= h <= 8300000000, 0 <= h*s <= 9223372036854775808;
        let u = p%h;
        let v = h*t-b;
        assert(0 <= s*v <= s*t) by(nonlinear_arith) requires s>=0, 0 <= v < t;
        assert(initial()-s*b == t*u+s*v) by(nonlinear_arith)
            requires p == h*s+u, v == h*t-b, initial() == t*p;
        lemma_fundamental_div_mod_converse(initial(),double(),32768,0);
    }

    pub(super) proof fn product(s:int,e:int)
        requires 0 <= s < 11200000000, 0 <= e < bound(),
        ensures 0 <= s*(e/split()) < 79228162514264337593543950336int,
    {
        assert(0 <= s*(e/split()) < 79228162514264337593543950336int) by(nonlinear_arith)
            requires 0 <= s < 11200000000, 0 <= e/split() <= bound()/split();
    }

    // For E=2^143-s*b, discard u low bits from E and v from the
    // correction product. D=2^114. The exact residual identity is
    // D*(2^172-seed*b) = E^2 + b*(s*u + 2^52*v).
    pub(super) proof fn finish(b:int,s:int,e:int,c:int)
        requires input(b), 0 <= s < 11200000000, 0 <= e < bound(),
            e == initial()-s*b, c == s*(e/split())/divisor(),
        ensures ({
            let seed = s*536870912+c;
            0 <= seed < 9223372036854775808 && 0 <= scale()-seed*b < seed_bound()
        }),
    {
        let f = split();
        let d = f*divisor();
        let u = e%f;
        let w = e/f;
        let v = (s*w)%divisor();
        let p = initial();
        assert(split()*divisor()*scale() == initial()*initial()) by(compute_only);
        assert(bound()*bound()+crate::newton::limit()*(11200000000*split()+split()*divisor()) < split()*divisor()*seed_bound()) by(compute_only);
        let seed = s*536870912+c;
        lemma_fundamental_div_mod(e,f);
        lemma_fundamental_div_mod(s*w,divisor());
        product(s,e);
        assert(0 <= c < 17179869184);
        assert(0 <= seed < 9223372036854775808);
        let loss = s*u+f*v;
        assert(d*c == s*e-loss) by(nonlinear_arith)
            requires e == f*w+u, s*w == divisor()*c+v, d == f*divisor(), loss == s*u+f*v;
        assert(d*seed == p*s+s*e-loss) by(nonlinear_arith)
            requires seed == s*536870912+c, d*c == s*e-loss, p == d*536870912;
        assert(d*(scale()-seed*b) == e*e+b*loss) by(nonlinear_arith)
            requires d*seed == p*s+s*e-loss, e == p-s*b, d*scale() == p*p;
        assert(0 <= e*e < bound()*bound()) by(nonlinear_arith) requires 0 <= e < bound();
        assert(0 <= s*u <= 11200000000*f) by(nonlinear_arith)
            requires 0 <= s < 11200000000, 0 <= u < f;
        assert(0 <= b*loss <= crate::newton::limit()*(11200000000*f+d)) by(nonlinear_arith)
            requires 0 < b < crate::newton::limit(), 0 <= loss <= 11200000000*f+d;
        assert(0 <= d*(scale()-seed*b) < d*seed_bound());
        assert(0 <= scale()-seed*b < seed_bound()) by(nonlinear_arith)
            requires d > 0, 0 <= d*(scale()-seed*b) < d*seed_bound();
    }
}
