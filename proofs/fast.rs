//! Relate a 34-digit quotient and its remainder to the specification of the
//! final rounding.
use vstd::{
    arithmetic::power::pow,
    prelude::{
        SpecAdd, SpecBitOr, SpecEuclideanOrRealDiv, SpecMul, SpecOrd, SpecShl, SpecSub, int, nat,
        verus,
    },
};

use crate::{
    Kind, Rounding, Status,
    contract::increment,
    encoding::Decoded,
    limb_rounding::{side, ten},
    limb_steps::bit,
    newton,
};

verus! {
    pub(super) proof fn masks()
        ensures Status::EMPTY.0 == 0, Status::ROUNDED.0 == 256, (Status::ROUNDED.0 | Status::INEXACT.0) == 288,
    {
        assert((1u16 << 8) == 256u16) by(bit_vector);
        assert(((1u16 << 8) | (1u16 << 5)) == 288u16) by(bit_vector);
    }

    // The number (q + rem/d) 10^e rounded once to 34 digits, at an exponent
    // away from the limits.
    pub(super) open spec fn result(neg:bool,e:int,q:int,rem:int,d:int,mode:Rounding,z:(Decoded,Status)) -> bool {
        let raw = q+bit(rem != 0 && increment(mode,neg,q,side(rem,d,false)));
        let carry = raw == ten(34);
        let (w,s) = z;
        w.kind == Kind::Finite && w.neg == neg && w.coeff == (if carry {ten(33)} else {raw}) &&
        w.exp == e+bit(carry) && s.0 == (if rem == 0 {256u16} else {288u16})
    }
}

use vstd::{
    arithmetic::{
        div_mod::{lemma_fundamental_div_mod, lemma_fundamental_div_mod_converse},
        power::{lemma_pow_adds, lemma_pow_increases, lemma_pow_positive},
    },
    prelude::SpecEuclideanMod,
};

use crate::{
    Value, dispatch,
    limb_rounding::{count, counted, dropped, outcome},
    term_math::{length, mag},
};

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

    // The quotient retains k digits more than the 34 of the shortcut.
    pub(super) proof fn longer(v:Value,q:int,rem:int,d:int,k:nat)
        requires newton::input(q), 0 <= rem < d, length(mag(v),v.m.digits as int),
            mag(v) == q*pow(10,k) + rem*pow(10,k)/d,
        ensures v.m.digits == 34+k, count(mag(v)) == 34+k,
            mag(v)/ten(k as int) == q, mag(v)%ten(k as int) == rem*pow(10,k)/d,
    {
        let t = pow(10,k);
        lemma_pow_positive(10,k);
        lemma_fundamental_div_mod(rem*t,d);
        let r = rem*t/d;
        assert(0 <= r < t) by(nonlinear_arith)
            requires 0 <= rem < d, t > 0, rem*t == d*r+(rem*t)%d, 0 <= (rem*t)%d < d;
        lemma_fundamental_div_mod_converse(mag(v),t,q,r);
        newton::powers();
        lemma_pow_adds(10,34,k);
        lemma_pow_adds(10,33,k);
        assert(newton::low()*t <= mag(v) < newton::limit()*t && 0 < mag(v)) by(nonlinear_arith)
            requires 0 < newton::low() <= q < newton::limit(), t>0, 0 <= r < t, mag(v) == q*t+r;
        if v.m.digits < 34+k {
            lemma_pow_increases(10,v.m.digits as nat,33+k);
        } else if v.m.digits > 34+k {
            lemma_pow_increases(10,34+k,(v.m.digits-1) as nat);
        }
        counted(mag(v),34+k as int);
    }

    // Division permits any denominator and any positive number of extra
    // positions.
    pub(super) proof fn same_rounding(v:Value,e:int,q:int,rem:int,d:int,mode:Rounding,z:(Decoded,Status),k:nat)
        requires
            newton::input(q), 0 <= rem < d, length(mag(v),v.m.digits as int),
            dispatch::bottom() <= e < dispatch::top(), k > 0, v.e+k == e,
            mag(v) == q*pow(10,k) + rem*pow(10,k)/d,
            v.tail == (rem*pow(10,k)%d != 0),
            result(v.neg,e,q,rem,d,mode,z),
        ensures
            dispatch::rounds(v,mode,z),
    {
        let t = pow(10,k);
        longer(v,q,rem,d,k);
        lemma_pow_positive(10,k);
        lemma_pow_adds(10,1,(k-1) as nat);
        vstd::arithmetic::power::lemma_pow1(10);
        guard(rem,d,t);
        newton::powers();
        reveal(outcome);
        assert(dropped(34,6144,34+k as int,v.e as int) == k);
        assert(side(rem*t/d,t,v.tail) == side(rem,d,false));
    }
}
