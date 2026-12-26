//! Connect decoded division to the common rounding relation.
use vstd::{
    arithmetic::power::{lemma_pow_adds, lemma_pow0, lemma_pow1, pow},
    prelude::{SpecAdd, SpecBitOr, SpecNeg, SpecOrd, SpecShl, SpecSub, int, nat, verus},
};

use crate::{
    Kind, Rounding, Status, Value,
    divide::quotient,
    encoding::Decoded,
    limb_rounding::{Seen, input, outcome},
    newton, quotient_math, short_division,
    term_math::{self, mag},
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

    // Etiny, Etop and Emin of decimal128, as in its layout.
    pub(super) open spec fn bottom() -> int { -6176 }
    pub(super) open spec fn top() -> int { 6111 }
    pub(super) open spec fn least() -> int { -6143 }

    pub(super) open spec fn valid(x:Decoded) -> bool {
        bottom() <= x.exp <= top() && x.coeff < newton::limit()
    }

    pub(super) open spec fn finite(a:Decoded,b:Decoded) -> bool {
        a.kind == Kind::Finite && b.kind == Kind::Finite && b.coeff > 0
    }

    pub(super) open spec fn regular(a:Decoded,b:Decoded) -> bool {
        finite(a,b) && a.coeff > 0
    }

    // A zero keeps its exponent and raises nothing, or defers.
    pub(super) open spec fn zero(neg:bool,e:int,z:Option<(Decoded,Status)>) -> bool {
        z.is_some() == (bottom() <= e <= top()) && (z.is_some() ==> {
            let (w,s) = z.unwrap();
            w.kind == Kind::Finite && w.neg == neg && w.coeff == 0 && w.exp == e && s.0 == 0
        })
    }

    pub(super) open spec fn direct(a:Decoded,b:Decoded,r:Rounding,
                                   z:Option<(Decoded,Status)>) -> bool {
        exists |t:(u128,u128,usize)| #[trigger] newton::path(a,b,r,z,t)
    }

    pub(super) open spec fn selected(a:Decoded,b:Decoded,r:Rounding,
                                     z:Option<(Decoded,Status)>) -> bool {
        if regular(a,b) { direct(a,b,r,z) }
        else if finite(a,b) { zero(a.neg != b.neg,a.exp-b.exp,z) }
        else { z.is_none() }
    }

    // The result is the final rounding of v to decimal128, with all flags.
    pub(super) open spec fn rounds(v:Value,r:Rounding,z:(Decoded,Status)) -> bool {
        let (w,s) = z;
        let x = Seen { neg:w.neg, infinite:false, coeff:w.coeff as int, e:w.exp as int };
        w.kind == Kind::Finite && outcome(34,6144,v.neg,mag(v),v.e as int,v.tail,r,x,s.0)
    }

    // The results that do not defer. An exact quotient of at most 34 digits
    // keeps its exponent, which is at least Emin. Any other leaves room for
    // a carry at Etop.
    pub(super) open spec fn common(v:Value) -> bool {
        let extra = v.m.digits-34;
        if extra > 0 { bottom() <= v.e+extra < top() } else { least() <= v.e <= top() }
    }

    pub(super) open spec fn witness(a:Decoded,b:Decoded,r:Rounding,
                                   z:Option<(Decoded,Status)>,v:Value) -> bool {
        quotient_math::quotient(a,b,v) && term_math::guarded(v,34) &&
        input(34,6144,mag(v),v.e as int,v.tail) &&
        z.is_some() == common(v) && (z.is_some() ==> rounds(v,r,z.unwrap()))
    }
}

verus! {
    // Execute the production dispatch. A second quotient supplies a
    // mathematical witness, only in this harness.
    pub(super) fn complete(a:Decoded,b:Decoded,r:Rounding,narrow:bool,powers:&[u128;39])
        -> (out:Option<(Decoded,Status)>)
        requires valid(a), valid(b), short_division::table(powers),
        ensures
            if regular(a,b) { exists |v:Value| #[trigger] witness(a,b,r,out,v) }
            else if finite(a,b) { zero(a.neg != b.neg,a.exp-b.exp,out) }
            else { out.is_none() },
    {
        let out = quotient(a,b,r,narrow,powers);
        if matches!(a.kind,Kind::Finite) && matches!(b.kind,Kind::Finite)
            && a.coeff != 0 && b.coeff != 0 {
            let v = Value::quotient(a,b,34);
            proof {
                let t = choose |t:(u128,u128,usize)| newton::path(a,b,r,out,t);
                newton::agree(a,b,t,r,v,out);
            }
        }
        out
    }
}
