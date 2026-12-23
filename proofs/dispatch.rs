//! Connect decoded division to the common rounding relation.
use vstd::{
    arithmetic::power::{lemma_pow_adds, lemma_pow0, lemma_pow1, pow},
    prelude::{SpecAdd, SpecBitOr, SpecNeg, SpecOrd, SpecShl, SpecSub, int, nat, verus},
};

use crate::{
    Kind, Rounding, Status, Value, contract,
    encoding::{Decoded, Format},
    newton, quotient_math, short_division, term_math,
};

verus! {
    // Model the digit interval established independently by Kani.
    pub(crate) const fn compact_digits(x:u128) -> (d:usize)
        requires 0 < x < newton::limit(),
        ensures short_division::operand(x,d),
    {
        proof {
            lemma_pow0(10);
            lemma_pow1(10);
            reveal(pow);
            assert(pow(10,34) == newton::limit()) by(compute_only);
        }
        let mut d = 1usize;
        let mut p = 10u128;
        while p <= x
            invariant 1 <= d <= 34, p == pow(10,d as nat), pow(10,(d-1) as nat) <= x,
                pow(10,34) == newton::limit(), 0 < x < newton::limit(),
            decreases 34-d,
        {
            proof { lemma_pow_adds(10,d as nat,1); lemma_pow1(10); }
            p *= 10;
            d += 1;
        }
        d
    }

    pub(super) open spec fn valid(x:Decoded) -> bool {
        -6176 <= x.exp <= 6111 && x.coeff < newton::limit()
    }

    pub(super) open spec fn regular(a:Decoded,b:Decoded) -> bool {
        a.kind == Kind::Finite && b.kind == Kind::Finite && a.coeff > 0 && b.coeff > 0
    }

    pub(super) open spec fn zero(f:Format,neg:bool,e:int,z:(Decoded,Status)) -> bool {
        let lo = contract::bottom(f);
        let hi = contract::top(f);
        z.0.kind == Kind::Finite && z.0.neg == neg && z.0.coeff == 0 &&
        z.0.exp == (if e < lo {lo} else if e > hi {hi} else {e}) &&
        z.1.0 == (if lo <= e <= hi {0u16} else {1u16})
    }

    pub(super) open spec fn special(f:Format,a:Decoded,b:Decoded,z:(Decoded,Status)) -> bool {
        let (v,s) = z;
        let neg = a.neg != b.neg;
        let signal = a.kind == Kind::Signaling || b.kind == Kind::Signaling;
        if signal || a.kind == Kind::Quiet || b.kind == Kind::Quiet {
            let k = if signal {Kind::Signaling} else {Kind::Quiet};
            let n = if a.kind == k {a} else {b};
            v.kind == Kind::Quiet && v.coeff == n.coeff && v.neg == n.neg &&
            v.exp == n.exp && s.0 == (if signal {64u16} else {0u16})
        } else if a.kind == Kind::Infinite && b.kind == Kind::Infinite {
            v.kind == Kind::Quiet && !v.neg && v.coeff == 0 && v.exp == 0 && s.0 == 64
        } else if b.kind == Kind::Infinite {
            v.kind == Kind::Finite && v.neg == neg && v.coeff == 0 &&
            v.exp == contract::bottom(f) && s.0 == 1
        } else if a.kind == Kind::Infinite || (b.coeff == 0 && a.coeff > 0) {
            v.kind == Kind::Infinite && v.neg == neg && v.exp == 0 && v.coeff == 0 &&
            s.0 == (if a.kind == Kind::Infinite {0u16} else {4u16})
        } else if b.coeff == 0 {
            v.kind == Kind::Quiet && !v.neg && v.coeff == 0 && v.exp == 0 && s.0 == 80
        } else {
            zero(f,neg,a.exp-b.exp,z)
        }
    }

    pub(super) open spec fn direct(f:Format,a:Decoded,b:Decoded,r:Rounding,
                                   z:Option<(Decoded,Status)>) -> bool {
        exists |t:(u128,u128,usize)| #[trigger] newton::path(f,a,b,r,z,t)
    }

    pub(super) open spec fn witness(f:Format,a:Decoded,b:Decoded,r:Rounding,
                                   z:(Decoded,Status),v:Value) -> bool {
        quotient_math::quotient(a,b,v) && term_math::guarded(v,f.p as nat) &&
        contract::round_input(f,v) && contract::round_result(f,v,r,z)
    }

    pub(super) open spec fn rounded(f:Format,a:Decoded,b:Decoded,r:Rounding,z:(Decoded,Status)) -> bool {
        exists |v:Value| #[trigger] witness(f,a,b,r,z,v)
    }

    pub(super) open spec fn selected(f:Format,a:Decoded,b:Decoded,r:Rounding,
                                     z:Option<(Decoded,Status)>) -> bool {
        if !regular(a,b) { z.is_some() && special(f,a,b,z.unwrap()) }
        else if f.p != 34 { z.is_none() }
        else { z.is_some() && (direct(f,a,b,r,z) ||
            (direct(f,a,b,r,None) && rounded(f,a,b,r,z.unwrap()))) }
    }
}

verus! {
    pub(super) proof fn masks()
        ensures Status::CLAMPED.0 == 1, Status::INVALID_OPERATION.0 == 64,
            Status::DIVISION_BY_ZERO.0 == 4,
            (Status::INVALID_OPERATION.0 | Status::DIVISION_UNDEFINED.0) == 80,
    {
        assert((1u16 << 0) == 1u16) by(bit_vector);
        assert((1u16 << 2) == 4u16) by(bit_vector);
        assert((1u16 << 6) == 64u16) by(bit_vector);
        assert(((1u16 << 6) | (1u16 << 4)) == 80u16) by(bit_vector);
    }
}

verus! {
    // Execute the production dispatch. A second quotient supplies a
    // mathematical witness on the shortcut, only in this harness.
    pub(super) fn complete(f:Format,a:Decoded,b:Decoded,r:Rounding,narrow:bool,powers:&[u128;39])
        -> (out:(Decoded,Status))
        requires contract::format(f), f.p == 34, valid(a), valid(b), short_division::table(powers),
        ensures if regular(a,b) { rounded(f,a,b,r,out) } else { special(f,a,b,out) },
    {
        let z = f.division_dispatch(a,b,r,narrow,powers);
        let out = z.unwrap();
        if matches!(a.kind,Kind::Finite) && matches!(b.kind,Kind::Finite)
            && a.coeff != 0 && b.coeff != 0 {
            let v = Value::quotient(a,b,34);
            proof {
                if direct(f,a,b,r,z) {
                    let t = choose |t:(u128,u128,usize)| newton::path(f,a,b,r,z,t);
                    newton::agree(f,a,b,t,r,v,z);
                    assert(witness(f,a,b,r,out,v));
                }
            }
        }
        out
    }
}
