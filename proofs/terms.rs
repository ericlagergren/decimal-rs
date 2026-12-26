//! Producer invariants at the boundary with decimal rounding.
use vstd::{
    arithmetic::{
        div_mod::{lemma_div_non_zero, lemma_multiply_divide_lt},
        power::{lemma_pow_increases, lemma_pow_positive, lemma_pow0, pow},
    },
    prelude::{
        SpecAdd, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecNeg, SpecOrd, SpecSub, int,
        nat, verus,
    },
};

use crate::{
    Value, Wide, contract,
    limb_math::{beyond, bounds, high},
    limb_rounding::{counted, input},
    limbs,
};

verus! {
    pub(super) open spec fn length(m:int,d:int)->bool {
        1 <= d <= 155 && 0 <= m < pow(10,d as nat) &&
        (if m == 0 { d == 1 } else { pow(10,(d-1) as nat) <= m })
    }

    // A witness for the digit interval independently checked on the
    // production implementation by proofs::wide::digit_interval.
    impl Wide {
        pub(super) const fn from_limbs(a: [u64; 8]) -> (z: Wide)
            ensures z.a == a, length(high(a,0),z.digits as int),
        {
            proof { bounds(a); lemma_pow0(10); }
            let mut n = 1i64;
            loop
                invariant
                    1 <= n <= 155, 0 <= high(a,0),
                    if high(a,0) == 0 { n == 1 } else { pow(10,(n-1) as nat) <= high(a,0) },
                decreases 155-n,
            {
                let (q,_,_) = limbs::cut(a,n,false);
                proof {
                    let m = high(a,0);
                    let d = pow(10,n as nat);
                    bounds(q);
                    lemma_pow_positive(10,n as nat);
                    if m >= d { lemma_div_non_zero(m,d); }
                    else { lemma_multiply_divide_lt(m,d,1); }
                    if n == 155 { beyond(a,155); }
                }
                if matches!(limbs::narrow(q),Some(0)) {
                    return Wide {a, digits:n};
                }
                n += 1;
            }
        }
    }

    pub(super) open spec fn mag(v:Value)->int { high(v.m.a,0) }

    pub(super) open spec fn exact(v:Value)->bool {
        !v.tail && length(mag(v),v.m.digits as int) && v.m.digits <= 78 &&
        -5000000000 <= v.e <= 5000000000
    }

    pub(super) open spec fn guarded(v:Value,p:nat)->bool {
        length(mag(v),v.m.digits as int) && -6000000000 <= v.e <= 6000000000 &&
        (v.tail ==> mag(v) >= pow(10,p))
    }

    // A tail always follows at least one guard digit.
    pub(super) proof fn ready(v:Value)
        requires guarded(v,34),
        ensures input(34,6144,mag(v),v.e as int,v.tail),
    {
        if mag(v) > 0 { counted(mag(v),v.m.digits as int); }
        if v.tail && v.m.digits <= 34 {
            lemma_pow_increases(10,v.m.digits as nat,34);
        }
    }
}

use vstd::arithmetic::power::{lemma_pow_adds, lemma_pow_strictly_increases};

verus! {
    pub(super) open spec fn lead(v:Value)->int {
        if mag(v) == 0 { i64::MIN as int } else { v.e + v.m.digits - 1 }
    }

    pub(super) open spec fn quantum(a:Value,b:Value)->int {
        let low = if a.e <= b.e {a.e as int} else {b.e as int};
        let top = if lead(a) >= lead(b) {lead(a)} else {lead(b)};
        if top <= low+80 {low} else {top-80}
    }

    pub(super) open spec fn aligned(v:Value,e:i64,x:int,t:bool)->bool {
        if v.e >= e {
            x == mag(v)*pow(10,(v.e-e) as nat) && !t
        } else {
            let d = pow(10,(e-v.e) as nat);
            x == mag(v)/d && t == (mag(v)%d != 0)
        }
    }

    pub(super) proof fn align_up(v:Value,e:i64)
        requires exact(v), mag(v)>0, v.e >= e, lead(v) <= e+80,
        ensures 0 <= v.e-e <= 80,
                0 <= mag(v)*pow(10,(v.e-e) as nat) < pow(10,81),
                lead(v) == e+80 ==> pow(10,80) <= mag(v)*pow(10,(v.e-e) as nat),
    {
        let m = mag(v);
        let d = v.m.digits as nat;
        let k = (v.e-e) as nat;
        lemma_pow_positive(10,k);
        lemma_pow_adds(10,d,k);
        lemma_pow_adds(10,(d-1) as nat,k);
        lemma_pow_increases(10,d+k,81);
        vstd::arithmetic::mul::lemma_mul_strict_inequality(m,pow(10,d),pow(10,k));
        vstd::arithmetic::mul::lemma_mul_inequality(pow(10,(d-1) as nat),m,pow(10,k));
        lemma_pow_positive(10,(d-1) as nat);
        assert(0 <= m*pow(10,k)) by(nonlinear_arith) requires 0 <= m, 0 < pow(10,k);
    }

    pub(super) proof fn aligned_bounds(v:Value,e:i64,x:int,t:bool)
        requires exact(v), lead(v) <= e+80, -5000000080 <= e <= 5000000080,
                 aligned(v,e,x,t),
        ensures 0 <= x < pow(10,81),
                lead(v) == e+80 ==> pow(10,80) <= x && !t,
                t ==> x < pow(10,78) && v.e < e,
    {
        if v.e >= e {
            if mag(v) != 0 { align_up(v,e); }
            lemma_pow_positive(10,81);
        } else {
            let d = pow(10,(e-v.e) as nat);
            lemma_pow_positive(10,(e-v.e) as nat);
            lemma_pow_increases(10,v.m.digits as nat,78);
            lemma_pow_increases(10,78,81);
            vstd::arithmetic::div_mod::lemma_div_pos_is_pos(mag(v),d);
            vstd::arithmetic::div_mod::lemma_div_is_ordered_by_denominator(mag(v),1,d);
        }
    }

    pub(super) proof fn separation(a:Value,b:Value,e:i64,x:int,y:int,ta:bool,tb:bool)
        requires exact(a), exact(b), e == quantum(a,b),
            aligned(a,e,x,ta), aligned(b,e,y,tb),
        ensures
            0 <= x, 0 <= y, x+y < crate::accumulate_math::base(8),
            ta ==> !tb && x+1+pow(10,79) <= y,
            tb ==> !ta && y+1+pow(10,79) <= x,
            pow(10,79) > 0,
    {
        aligned_bounds(a,e,x,ta); aligned_bounds(b,e,y,tb);
        crate::accumulate_math::capacity();
        reveal(pow);
        assert(2*pow(10,81) < pow(10,124)) by(compute_only);
        assert(pow(10,79)+pow(10,78) < pow(10,80)) by(compute_only);
        lemma_pow_positive(10,79);
    }
}

verus! {
    pub(super) proof fn short(m:int,d:int)
        requires 0 <= m < pow(10,78), length(m,d),
        ensures d <= 78,
    {
        if d > 78 { lemma_pow_increases(10,78,(d-1) as nat); }
    }

    pub(super) open spec fn integer(v:Value,e:i64)->int {
        if v.e >= e { mag(v)*pow(10,(v.e-e) as nat) }
        else { mag(v)/pow(10,(e-v.e) as nat) }
    }

    pub(super) open spec fn fraction(v:Value,e:i64)->bool {
        v.e < e && mag(v)%pow(10,(e-v.e) as nat) != 0
    }

    // The signed integral part at the selected exponent needs a unit
    // correction exactly when the omitted fraction opposes its sign.
    pub(super) open spec fn sum(a:Value,b:Value,floor:bool,z:Value)->bool {
        let x = integer(a,z.e);
        let y = integer(b,z.e);
        let ta = fraction(a,z.e);
        let tb = fraction(b,z.e);
        let cancel = if a.neg == b.neg {a.neg} else {floor};
        let signed = (if a.neg {0-x} else {x}) + (if b.neg {0-y} else {y});
        let borrow = (ta && a.neg != z.neg) || (tb && b.neg != z.neg);
        let integral = mag(z) + (if borrow {1int} else {0int});
        z.e == quantum(a,b) && !(ta && tb) && z.tail == (ta || tb) &&
        signed == (if z.neg {0-integral} else {integral}) &&
        (signed == 0 ==> !z.tail && z.neg == cancel)
    }
}

verus! {
    pub(super) open spec fn operand(a:crate::encoding::Decoded)->bool {
        -2500000000 <= a.exp <= 2500000000
    }
}

verus! {
    // An arbitrary target scale may keep all digits. With a 39-digit
    // budget the only such sticky inputs are already out of u128 range.
    pub(super) proof fn scaled_ready(v:Value,p:nat,s:i32)
        requires guarded(v,p), p >= 39,
        ensures contract::scale_input(v,s),
    {
        lemma_pow_increases(10,39,p);
        reveal(pow);
        assert(pow(10,39) > u128::MAX) by(compute_only);
    }

    // The .NET fit loop only visits scales with at most 29 integer digits.
    pub(super) proof fn dotnet_ready(v:Value,s:i32)
        requires guarded(v,30), v.e + v.m.digits - 1 + s <= 28,
        ensures contract::scale_input(v,s),
    {
        if v.m.digits <= 30 {
            lemma_pow_increases(10,v.m.digits as nat,30);
        }
    }
}
