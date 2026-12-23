//! Relate a quotient and proper remainder to the shared rounding specification.
use vstd::{
    arithmetic::power::pow,
    prelude::{
        SpecAdd, SpecBitOr, SpecEuclideanOrRealDiv, SpecMul, SpecOrd, SpecShl, SpecSub, int, nat,
        verus,
    },
};

use crate::{
    Kind, Ordering, Rounding, Status, Summary, contract,
    encoding::{Decoded, Format},
};

verus! {
    pub(super) proof fn masks()
        ensures Status::ROUNDED.0 == 256, (Status::ROUNDED.0 | Status::INEXACT.0) == 288,
                (Status::OVERFLOW.0 | Status::INEXACT.0 | Status::ROUNDED.0) == 416,
    {
        assert((1u16 << 8) == 256u16) by(bit_vector);
        assert(((1u16 << 8) | (1u16 << 5)) == 288u16) by(bit_vector);
        assert(((1u16 << 7) | (1u16 << 5) | (1u16 << 8)) == 416u16) by(bit_vector);
    }

    pub(super) proof fn limits()
        ensures pow(10,7) == 10000000,
                pow(10,16) == 10000000000000000,
                pow(10,34) == 10000000000000000000000000000000000int,
    {
        reveal(pow);
        assert(pow(10,7) == 10000000) by(compute_only);
        assert(pow(10,16) == 10000000000000000) by(compute_only);
        assert(pow(10,34) == 10000000000000000000000000000000000int) by(compute_only);
    }

    pub(super) open spec fn reduced(f:Format,q:u128) -> bool {
        let limit = pow(10,f.p as nat);
        contract::format(f) && limit / 10 <= q < limit
    }

    // Normalize the cut to one guard position. Its exact value is immaterial
    // once the quotient, loss and relation to the midpoint are known.
    pub(super) open spec fn result(f:Format,neg:bool,e:i64,q:u128,rem:u128,d:u128,
                                  mode:Rounding,z:(Decoded,Status)) -> bool {
        contract::finish(f, Summary {
            neg, e:(e-1) as i64, digits:(f.p+1) as i64, shift:1, zero:false,
            quotient:Some(q), lost:rem != 0,
            half:if 2*rem < d { Ordering::Less } else if 2*rem == d { Ordering::Equal }
                 else { Ordering::Greater },
        }, mode,z)
    }

    pub(super) open spec fn overflow(f:Format,neg:bool,r:Rounding,z:(Decoded,Status)) -> bool {
        let (x,s) = z;
        x.neg == neg && s.0 == contract::flags(false,true,true,false,true) &&
        if contract::to_infinity(r,neg) {
            x.kind == Kind::Infinite && x.coeff == 0 && x.exp == 0
        } else {
            x.kind == Kind::Finite && x.coeff == pow(10,f.p as nat)-1 && x.exp == contract::top(f)
        }
    }
}

use vstd::{
    arithmetic::{
        div_mod::{lemma_fundamental_div_mod, lemma_fundamental_div_mod_converse},
        power::{lemma_pow_adds, lemma_pow_increases, lemma_pow_positive},
    },
    prelude::SpecEuclideanMod,
};

use crate::{Value, term_math::mag};

verus! {
    // A wide quotient retains k more digits and a sticky bit. Even when
    // the exact ratio repeats, the extra fraction can only break a tie.
    proof fn guard(rem:int,d:int,t:int)
        requires 0 <= rem < d, t > 0, t%2 == 0,
        ensures ({
            let r = rem*t/d;
            let tail = rem*t%d != 0;
            0 <= r < t && (rem != 0) == (r != 0 || tail) &&
            (2*rem < d) == (2*r < t) &&
            (2*rem == d) == (2*r == t && !tail)
        }),
    {
        lemma_fundamental_div_mod(rem*t,d);
        lemma_fundamental_div_mod(t,2);
        let r = rem*t/d;
        let s = rem*t%d;
        let h = t/2;
        assert(0 <= r < t && (rem != 0) == (r != 0 || s != 0)) by(nonlinear_arith)
            requires 0 <= rem < d, t > 0, 0 <= s < d, rem*t == d*r+s;
        assert((2*rem < d) == (rem*t < d*h) && (2*rem == d) == (rem*t == d*h))
            by(nonlinear_arith) requires t == 2*h, h > 0;
        assert((d*r+s < d*h) == (r < h) && (d*r+s == d*h) == (r == h && s == 0))
            by(nonlinear_arith) requires 0 <= s < d;
    }

    // For decimal reductions d = 10^k and the tail is empty. Division
    // permits any denominator and any positive number of extra positions.
    pub(super) proof fn same_rounding(f:Format,v:Value,e:i64,q:u128,rem:u128,d:u128,
                                      mode:Rounding,z:(Decoded,Status),k:nat)
        requires
            contract::round_input(f,v), reduced(f,q), rem < d,
            contract::bottom(f) <= e < contract::top(f), k > 0, v.e+k == e,
            mag(v) == q*pow(10,k) + rem*pow(10,k)/(d as int),
            v.tail == (rem*pow(10,k)%(d as int) != 0),
        ensures
            result(f,v.neg,e,q,rem,d,mode,z) == contract::round_result(f,v,mode,z),
    {
        let t = pow(10,k);
        let p = f.p as nat;
        let limit = pow(10,p);
        limits();
        lemma_pow_positive(10,k);
        lemma_pow_adds(10,1,(k-1) as nat);
        vstd::arithmetic::power::lemma_pow1(10);
        guard(rem as int,d as int,t);
        let r = rem*t/(d as int);
        lemma_fundamental_div_mod_converse(mag(v),t,q as int,r);
        lemma_pow_adds(10,p,k);
        lemma_pow_adds(10,(p-1) as nat,1);
        lemma_pow_adds(10,(p-1) as nat,k);
        let low = pow(10,(p-1) as nat);
        assert(low == limit/10);
        assert(0 < mag(v) && low*t <= mag(v) < limit*t) by(nonlinear_arith)
            requires 0 < low <= q < limit, t>0, 0 <= r < t, mag(v) == q*t+r;
        if v.m.digits < p+k {
            lemma_pow_increases(10,v.m.digits as nat,((p-1) as nat)+k);
        } else if v.m.digits > p+k {
            lemma_pow_increases(10,p+k,(v.m.digits-1) as nat);
        }
        assert(v.m.digits == p+k);
        assert(contract::round_view(f,v).shift == k);
    }

    // An addition carry at Etop discards exactly one digit. Even the
    // truncated coefficient, shifted back to Etop, cannot fit.
    pub(super) proof fn top_carry(f:Format,v:Value,r:Rounding,z:(Decoded,Status))
        requires contract::round_input(f,v), !v.tail, v.e == contract::top(f),
            pow(10,f.p as nat) <= mag(v) < 2*pow(10,f.p as nat),
        ensures overflow(f,v.neg,r,z) == contract::round_result(f,v,r,z),
    {
        let p = f.p as nat;
        let limit = pow(10,p);
        limits();
        vstd::arithmetic::power::lemma_pow1(10);
        lemma_pow_adds(10,p,1);
        if v.m.digits <= p {
            lemma_pow_increases(10,v.m.digits as nat,p);
        } else if v.m.digits > p+1 {
            lemma_pow_increases(10,p+1,(v.m.digits-1) as nat);
        }
        assert(v.m.digits == p+1);
        assert(contract::round_view(f,v).shift == 1);
        assert(mag(v)/10*10 >= limit);
    }
}
