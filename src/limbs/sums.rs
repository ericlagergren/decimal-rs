//! Exact sums of nearby decimals and their quotient. Verus checks this file
//! for sums of up to 1,024 limbs.
#![expect(
    clippy::indexing_slicing,
    reason = "Verus checks every index in this file"
)]

#[cfg(verus_keep_ghost)]
use vstd::{
    arithmetic::power::pow,
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecNeg, SpecOrd, SpecSub,
        View, int, nat, old, proof, proof_decl, verus_spec,
    },
    slice::SliceAdditionalSpecFns,
};

use super::steps::{digit, inverse, inverse_pair};
#[cfg(verus_keep_ghost)]
use crate::{
    limb_loops::{self as loops, two},
    limb_steps::{self as math, base, bit, inverts, value, weight},
    limb_sums::{self as sums, amount, number, roomy},
};

/// Largest power of ten in a word.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
const WORD: u32 = 19;

/// An upper bound on the bits that a factor of 10^n adds.
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires n <= 1000000,
    ensures z == sums::growth(n as int),
))]
const fn growth(n: u64) -> u64 {
    n * 10 / 3 + 1
}

/// Number of limbs up to the last nonzero one.
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures z <= a.len(), forall|i: int| z <= i < a.len() ==> a[i] == 0, z > 0 ==> a[z-1] != 0,
))]
const fn length(a: &[u64]) -> usize {
    let mut n = a.len();
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant_except_break n <= a.len(), forall|i: int| n <= i < a.len() ==> a[i] == 0,
        ensures n <= a.len(), forall|i: int| n <= i < a.len() ==> a[i] == 0, n > 0 ==> a[n-1] != 0,
        decreases n,
    ))]
    while n > 0 && a[n - 1] == 0 {
        n -= 1;
    }
    n
}

/// Multiply the first n limbs by 10^places. Return the new length. The
/// caller has checked that the product fits.
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires n <= N, forall|i: int| n <= i < N ==> old(a)[i] == 0, n > 0 ==> old(a)[n-1] != 0,
        value(*old(a),N as int)*pow(10,places as nat) < weight(N as int),
    ensures value(*final(a),N as int) == value(*old(a),N as int)*pow(10,places as nat),
        z <= N, forall|i: int| z <= i < N ==> final(a)[i] == 0, z > 0 ==> final(a)[z-1] != 0,
))]
const fn scale<const N: usize>(a: &mut [u64; N], mut n: usize, mut places: u64) -> usize {
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost (all, total) = (places, value(*a,N as int)*pow(10,places as nat));
        sums::one_power();
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant n <= N, total < weight(N as int), value(*a,N as int)*pow(10,places as nat) == total,
            forall|i: int| n <= i < N ==> a[i] == 0, n > 0 ==> a[n-1] != 0,
        decreases places,
    ))]
    while places > 0 {
        let k = if places > WORD as u64 {
            WORD
        } else {
            places as u32
        };
        let ten = 10u64.pow(k);
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost first = *a; }
        let (mut carry, mut i) = (0, 0);
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant i <= n <= N, value(*a,i as int)+carry*weight(i as int) == value(first,i as int)*ten,
                forall|j: int| i <= j < N ==> a[j] == first[j], n > 0 ==> first[n-1] != 0,
                forall|j: int| n <= j < N ==> first[j] == 0,
            decreases n-i,
        ))]
        while i < n {
            #[cfg(verus_keep_ghost)]
            proof_decl! {
                let ghost (before, from) = (*a, carry);
                math::product(a[i as int] as int,ten as int,base());
            }
            let t = a[i] as u128 * ten as u128 + carry as u128;
            a[i] = t as u64;
            carry = (t >> 64) as u64;
            #[cfg(verus_keep_ghost)]
            proof! {
                math::halves(t);
                math::frame(before,*a,i as int);
                math::column(value(*a,i as int),weight(i as int),first[i as int]*ten,a[i as int] as int,
                    from as int,carry as int);
                math::spread(value(first,i as int),first[i as int] as int,weight(i as int),ten as int);
            }
            i += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            sums::scaled_once(first,*a,n as int,carry as int,ten as int,k as nat,places as nat,total);
            assert forall|j: int| n <= j < N implies a[j] == 0 by { assert(a[j] == first[j]); }
        }
        if carry != 0 {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost before = *a; }
            a[n] = carry;
            n += 1;
            #[cfg(verus_keep_ghost)]
            proof! { math::frame(before,*a,n-1); math::zeros(*a,n as int,N as int); }
        }
        places -= k as u64;
    }
    n
}

/// Sum of signed terms, at the finest exponent so far.
#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) struct Total<const L: usize> {
    /// Magnitudes of the positive and of the negative terms.
    pub(super) sums: [[u64; L]; 2],
    /// Exponent of both sums, or the largest integer before the first term.
    pub(super) e: i64,
    /// Every aligned term is below 2^top. The last limb is free for the
    /// carries of up to 2^64 terms.
    pub(crate) top: u64,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
impl<const L: usize> Total<L> {
    /// No terms.
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires 1 <= L <= 1024,
        ensures roomy(z,0), forall|s: int, f: int| 0 <= s < 2 ==> #[trigger] amount(z,s,f) == 0,
    ))]
    pub(crate) const fn new() -> Self {
        let z = Self {
            sums: [[0; L]; 2],
            e: i64::MAX,
            top: 0,
        };
        #[cfg(verus_keep_ghost)]
        proof! {
            math::zeros(z.sums[0],0,L as int);
            math::zeros(z.sums[1],0,L as int);
            assert forall|s: int, f: int| 0 <= s < 2 implies #[trigger] amount(z,s,f) == 0 by { sums::nothing(z,s,f); }
        }
        z
    }

    /// Add an exact term. Return false if the buffer is too short.
    #[cfg_attr(not(debug_assertions), inline(always))]
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires exists|c: int| 0 <= c < base() && roomy(*old(self),c), -sums::FAR <= e <= sums::FAR,
        ensures z ==> forall|c: int| 0 <= c < base() && #[trigger] roomy(*old(self),c) ==> roomy(*final(self),c+1),
            z ==> final(self).e <= old(self).e && (value(*m,8) != 0 ==> final(self).e <= e),
            z ==> forall|s: int, f: int| 0 <= s < 2 && f <= final(self).e ==> #[trigger] amount(*final(self),s,f)
                == amount(*old(self),s,f)+(if s == bit(neg) { value(*m,8)*pow(10,(e-f) as nat) } else { 0 }),
    ))]
    pub(crate) const fn add_limbs(&mut self, m: &[u64; 8], e: i64, neg: bool) -> bool {
        let mut n = length(m);
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost first = *self;
            let ghost some = choose|c: int| 0 <= c < base() && roomy(*self,c);
            math::zeros(*m,n as int,8);
        }
        if n == 0 {
            #[cfg(verus_keep_ghost)]
            proof! { sums::unchanged(*self,value(*m,8),e as int); }
            return true;
        }
        if e != self.e && !self.align(e) {
            return false;
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost aligned = *self;
            assert(roomy(aligned,some));
        }
        let gap = (e - self.e) as u64;
        let mut top = 64 * n as u64;
        if gap != 0 {
            top += growth(gap);
        }
        let most = 64 * (L as u64 - 1);
        #[cfg(verus_keep_ghost)]
        proof! { sums::term_bits(*m,n as int,gap as int); }
        if top > most {
            // Count the leading zeros only for a term that needs it.
            top -= m[n - 1].leading_zeros() as u64;
            if top > most {
                return false;
            }
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost added = value(*m,8)*pow(10,gap as nat);
            assert(0 < added < two(top as int));
            sums::term_fits(added,top as int,L as int);
        }
        if top > self.top {
            self.top = top;
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost (high, side) = (self.top as int, bit(neg));
            sums::accepts(aligned,some,side,*m,n as int,gap as int,added,top as int,high);
        }
        let sum = &mut self.sums[neg as usize];
        if gap == 0 {
            accumulate(sum, m, n);
        } else {
            let mut term = [0; L];
            let mut i = 0;
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant i <= n <= 8, n <= L, forall|j: int| 0 <= j < i ==> term[j] == m[j],
                    forall|j: int| i <= j < L ==> term[j] == 0,
                decreases n-i,
            ))]
            while i < n {
                term[i] = m[i];
                i += 1;
            }
            #[cfg(verus_keep_ghost)]
            proof! { sums::copied(*m,term,n as int); }
            n = scale(&mut term, n, gap);
            #[cfg(verus_keep_ghost)]
            proof! { math::zeros(term,n as int,L as int); }
            accumulate(sum, &term, n);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            sums::accepted(first,aligned,*self,side,value(*m,8),e as int,added);
        }
        true
    }

    /// Lower the exponent to that of a new term.
    #[cold]
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires exists|c: int| 0 <= c < base() && roomy(*old(self),c), -sums::FAR <= e <= sums::FAR,
        ensures z ==> forall|c: int| 0 <= c < base() && #[trigger] roomy(*old(self),c) ==> roomy(*final(self),c),
            z ==> final(self).e <= old(self).e && final(self).e <= e <= final(self).e+20*L,
            z ==> forall|s: int, f: int| 0 <= s < 2 && f <= final(self).e
                ==> #[trigger] amount(*final(self),s,f) == amount(*old(self),s,f),
    ))]
    const fn align(&mut self, e: i64) -> bool {
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost first = *self;
            let ghost some = choose|c: int| 0 <= c < base() && roomy(*self,c);
            assert forall|s: int, f: int| 0 <= s < 2 && first.e == i64::MAX implies #[trigger] amount(first,s,f) == 0 by {
                sums::nothing(first,s,f);
            }
        }
        if self.e == i64::MAX {
            self.e = e;
        }
        if e >= self.e {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|s: int, f: int| 0 <= s < 2 && first.e == i64::MAX implies #[trigger] amount(*self,s,f) == 0 by {
                    sums::nothing(*self,s,f);
                }
            }
            return e - self.e <= (20 * L) as i64;
        }
        let gap = (self.e - e) as u64;
        if gap > 20 * L as u64 || self.top + growth(gap) > 64 * (L as u64 - 1) {
            return false;
        }
        self.top += growth(gap);
        self.e = e;
        let mut i = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant i <= 2, 0 <= some < base(), roomy(first,some), gap <= 20*L, first.e != i64::MAX,
                self.top == first.top+sums::growth(gap as int), self.top <= 64*(L-1),
                self.e == e, e == first.e-gap,
                forall|s: int| i <= s < 2 ==> self.sums[s] == first.sums[s],
                forall|s: int| 0 <= s < i ==>
                    value(#[trigger] self.sums[s],L as int) == value(first.sums[s],L as int)*pow(10,gap as nat),
            decreases 2-i,
        ))]
        while i < 2 {
            #[cfg(verus_keep_ghost)]
            proof! { sums::room_to_scale(first,some,i as int,gap as int); }
            let n = length(&self.sums[i]);
            scale(&mut self.sums[i], n, gap);
            i += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|c: int| 0 <= c < base() && #[trigger] roomy(first,c) implies roomy(*self,c) by {
                sums::room_to_scale(first,c,0,gap as int);
                sums::room_to_scale(first,c,1,gap as int);
            }
            assert forall|s: int, f: int| 0 <= s < 2 && f <= self.e implies #[trigger] amount(*self,s,f) == amount(first,s,f) by {
                sums::finer(0,value(first.sums[s],L as int),gap as int,self.e-f);
            }
        }
        true
    }

    /// Magnitude of the sum and whether it is negative.
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        ensures ({ let x = value(self.sums[0],L as int)-value(self.sums[1],L as int);
            z.1 == (x < 0) && value(z.0,L as int) == if x < 0 { -x } else { x } }),
    ))]
    pub(crate) const fn finish(&self) -> ([u64; L], bool) {
        let [a, b] = &self.sums;
        let mut i = L;
        let mut neg = false;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant *a == self.sums[0], *b == self.sums[1],
            invariant_except_break i <= L, !neg, forall|j: int| i <= j < L ==> a[j] == b[j],
            ensures (!neg && forall|j: int| 0 <= j < L ==> a[j] == b[j])
                || neg == (value(*a,L as int) < value(*b,L as int)),
            decreases i,
        ))]
        while i > 0 {
            i -= 1;
            if a[i] != b[i] {
                neg = a[i] < b[i];
                #[cfg(verus_keep_ghost)]
                proof! { sums::decided(*a,*b,i as int,L as int); }
                break;
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! { if forall|j: int| 0 <= j < L ==> a[j] == b[j] { math::frame(*a,*b,L as int); } }
        let (a, b) = if neg { (b, a) } else { (a, b) };
        #[cfg(verus_keep_ghost)]
        proof! { math::bounded(*a,L as int); math::bounded(*b,L as int); }
        let (mut z, mut borrow, mut i) = ([0; L], false, 0);
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant i <= L,
                value(*a,i as int)-value(*b,i as int) == value(z,i as int)-bit(borrow)*weight(i as int),
            decreases L-i,
        ))]
        while i < L {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost (before, from) = (z, borrow); }
            let (t, c) = a[i].overflowing_sub(b[i]);
            let (t, d) = t.overflowing_sub(borrow as u64);
            z[i] = t;
            borrow = c | d;
            #[cfg(verus_keep_ghost)]
            proof! {
                math::frame(before,z,i as int);
                assert(bit(borrow) == bit(c)+bit(d));
                sums::borrowed(value(z,i as int),value(*a,i as int),value(*b,i as int),a[i as int] as int,b[i as int] as int,
                    t as int,bit(from),bit(borrow),weight(i as int));
            }
            i += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! { math::bounded(z,L as int); sums::no_borrow(borrow,weight(L as int)); }
        (z, neg)
    }

    /// Exponent of the sum, if there was a nonzero term.
    #[cfg_attr(verus_keep_ghost, verus_spec(z => ensures z == self.e))]
    pub(crate) const fn exponent(&self) -> i64 {
        self.e
    }
}

/// Add n limbs. The sum fits because the last limb only takes carries.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(
    requires n <= N, n <= L, value(*old(sum),L as int)+value(*x,n as int) < weight(L as int),
    ensures value(*final(sum),L as int) == value(*old(sum),L as int)+value(*x,n as int),
))]
const fn accumulate<const L: usize, const N: usize>(sum: &mut [u64; L], x: &[u64; N], n: usize) {
    let (mut carry, mut i) = (false, 0);
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost total = value(*sum,L as int); }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= n, n <= N, n <= L,
            value(*sum,L as int)+bit(carry)*weight(i as int) == total+value(*x,i as int),
        decreases n-i,
    ))]
    while i < n {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost (before, from) = (*sum, carry); }
        let (t, c) = sum[i].overflowing_add(x[i]);
        let (t, d) = t.overflowing_add(carry as u64);
        sum[i] = t;
        carry = c | d;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(bit(carry) == bit(c)+bit(d));
            loops::replaced(before,*sum,i as int,L as int);
            sums::carried_on(before[i as int] as int,x[i as int] as int,t as int,bit(from),bit(carry),weight(i as int));
        }
        i += 1;
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= L, total+value(*x,n as int) < weight(L as int),
            value(*sum,L as int)+bit(carry)*weight(i as int) == total+value(*x,n as int),
        decreases L-i,
    ))]
    while carry {
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost before = *sum;
            math::bounded(*sum,L as int);
            assert(1*weight(i as int) == weight(i as int));
        }
        (sum[i], carry) = sum[i].overflowing_add(1);
        #[cfg(verus_keep_ghost)]
        proof! {
            loops::replaced(before,*sum,i as int,L as int);
            sums::carried_on(before[i as int] as int,0,sum[i as int] as int,1,bit(carry),weight(i as int));
        }
        i += 1;
    }
}

/// Limbs of a scaled operand. A sum has at most 16 limbs, and the dividend
/// has at most 300 bits more than the divisor.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
const WORK: usize = 24;

/// Bits of the quotient, within a few. That is at least 80 digits, more than
/// any destination keeps, and fits eight limbs.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
const QUOTIENT: i64 = 280;

/// Quotient of nonzero integers in units of 10^-k, k itself, and whether
/// there is a remainder.
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires n.len() <= 16, d.len() <= 16, number(n@,n.len() as int) > 0, number(d@,d.len() as int) > 0,
    ensures -400 <= z.1 <= 400, value(z.0,8) >= pow(10,80),
        sums::quotient_of(number(n@,n.len() as int),number(d@,d.len() as int),z.1 as int,value(z.0,8),z.2),
))]
pub(crate) const fn quotient(n: &[u64], d: &[u64]) -> ([u64; 8], i64, bool) {
    let (mut p, mut q) = (length(n), length(d));
    #[cfg(verus_keep_ghost)]
    proof! { sums::none(n@,p as int); sums::none(d@,q as int); }
    let x = 64 * p as i64 - n[p - 1].leading_zeros() as i64;
    let y = 64 * q as i64 - d[q - 1].leading_zeros() as i64;
    // 1233 / 4096 is just below the decimal logarithm of two.
    let k = (QUOTIENT + y - x) * 1233 / 4096;
    let (mut a, mut b) = ([0; WORK], [0; WORK]);
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= p <= n.len(), n.len() <= 16, forall|j: int| 0 <= j < i ==> a[j] == n[j],
            forall|j: int| i <= j < WORK ==> a[j] == 0,
        decreases p-i,
    ))]
    while i < p {
        a[i] = n[i];
        i += 1;
    }
    i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= q <= d.len(), d.len() <= 16, forall|j: int| 0 <= j < i ==> b[j] == d[j],
            forall|j: int| i <= j < WORK ==> b[j] == 0,
        decreases q-i,
    ))]
    while i < q {
        b[i] = d[i];
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost (u, w) = (value(a,24), value(b,24));
        sums::sliced(n@,a,p as int);
        sums::sliced(d@,b,q as int);
        loops::leading_bit(a,p-1);
        loops::leading_bit(b,q-1);
        sums::quotient_range(value(a,24),value(b,24),x as int,y as int,k as int);
        sums::lighter(22,24);
    }
    if k >= 0 {
        p = scale(&mut a, p, k as u64);
    } else {
        q = scale(&mut b, q, -k as u64);
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        let (up, down) = (value(a,24), value(b,24));
        if k >= 0 {
            assert(up == u*pow(10,k as nat) && down == w);
        } else {
            assert(up == u && down == w*pow(10,(-k) as nat));
        }
        let least = pow(10,80);
        assert(0 < up && 0 < down && 1 <= least && least*down <= up);
        sums::enough(up,down,least);
        sums::limb_counts(a,p as int,b,q as int);
    }
    let (m, tail) = divide(a, p, b, q);
    (m, k, tail)
}

/// Shift left by less than 64 bits.
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires n < WORK, s < 64, forall|i: int| n <= i < WORK ==> a[i] == 0,
    ensures value(z,24) == value(a,24)*two(s as int), forall|i: int| n < i < WORK ==> z[i] == 0,
))]
const fn shifted(a: [u64; WORK], n: usize, s: u32) -> [u64; WORK] {
    #[cfg(verus_keep_ghost)]
    proof! { loops::halves_of_base(s as int); }
    if s == 0 {
        return a;
    }
    let (mut z, mut low, mut i) = ([0; WORK], 0, 0);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= n+1, n < WORK, 0 < s < 64, i <= n ==> low < 18446744073709551616,
            value(z,i as int)+low*weight(i as int) == value(a,i as int)*two(s as int),
            i > 0 ==> low == loops::above(a[i-1] as int,s as int), i == 0 ==> low == 0,
            forall|j: int| i <= j < WORK ==> z[j] == 0,
        decreases n+1-i,
    ))]
    while i <= n {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost (before, from) = (z, low); }
        z[i] = a[i] << s | low;
        low = a[i] >> (64 - s);
        #[cfg(verus_keep_ghost)]
        proof! {
            let below = if i == 0 { 0u64 } else { a[i-1] };
            sums::fused_low(a[i as int],below,s);
            math::frame(before,z,i as int);
            loops::shift_step(value(z,i as int),two(s as int),value(a,i as int),from as int,low as int,
                a[i as int] as int,z[i as int] as int,weight(i as int),0);
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        sums::nothing_above(s as int);
        assert(0*weight(n+1) == 0);
        math::zeros(z,n+1,24);
        math::zeros(a,n+1,24);
    }
    z
}

/// Long division of p limbs by q limbs, for a quotient of at most eight.
/// Return whether there is a remainder.
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires p < WORK, 0 < q < WORK, p < q+8, b[q-1] != 0, forall|i: int| p <= i < WORK ==> a[i] == 0,
        forall|i: int| q <= i < WORK ==> b[i] == 0, p > 0 ==> a[p-1] != 0,
        p >= q || value(a,24) > 0,
    ensures value(z.0,8) == value(a,24)/value(b,24), z.1 == (value(a,24)%value(b,24) != 0),
))]
const fn divide(a: [u64; WORK], p: usize, b: [u64; WORK], q: usize) -> ([u64; 8], bool) {
    let mut z = [0; 8];
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost (n, d) = (value(a,24),value(b,24));
        math::zeros(z,0,8);
        math::zeros(a,p as int,24);
        math::zeros(b,q as int,24);
        math::bounded(a,p as int);
    }
    if p < q {
        #[cfg(verus_keep_ghost)]
        proof! { sums::shorter(a,p as int,b,q as int); }
        return (z, true);
    }
    let s = b[q - 1].leading_zeros();
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost (a0, b0) = (a, b); }
    let (a, b) = (shifted(a, p, s), shifted(b, q, s));
    #[cfg(verus_keep_ghost)]
    proof! {
        sums::full(b0,b,q as int,s as int);
        if q > 1 { math::join(b[q-1],b[q-2]); }
        loops::halves_of_base(s as int);
    }
    let v = if q == 1 {
        inverse(b[0])
    } else {
        inverse_pair((b[q - 1] as u128) << 64 | b[q - 2] as u128)
    };
    // The bits shifted out at the top are below the leading limb of b.
    let mut j = p - q + 1;
    let (mut rem, mut i) = ([0; WORK], 0);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= q, j == p-q+1, q <= p < WORK, value(a,j+i) == value(a,j as int)+value(rem,i as int)*weight(j as int),
            forall|k: int| i <= k < WORK ==> rem[k] == 0,
        decreases q-i,
    ))]
    while i < q {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost before = rem; }
        rem[i] = a[j + i];
        #[cfg(verus_keep_ghost)]
        proof! {
            math::frame(before,rem,i as int);
            loops::weights(j as int,i as int);
            sums::stacked(value(rem,i as int),rem[i as int] as int,weight(i as int),weight(j as int));
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost (total, dv) = (n*two(s as int),value(b,q as int));
        math::zeros(a,p+1,24);
        math::zeros(b,q as int,24);
        math::bounded(a,j as int);
        sums::leading_part(value(a0,p as int),value(rem,q as int),value(a,j as int),b0,p as int,q as int,s as int);
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant j <= p-q+1, p-q+1 <= 8, 0 < q <= p < WORK, d > 0, two(s as int) >= 1,
            dv == value(b,q as int), dv == d*two(s as int), total == n*two(s as int), b[q-1] >= 9223372036854775808,
            forall|k: int| q <= k < WORK ==> b[k] == 0,
            q == 1 ==> inverts(b[0] as int,v as int,base()*base()),
            q > 1 ==> inverts(b[q-1]*base()+b[q-2],v as int,base()*base()*base()),
            value(rem,q as int) < dv, forall|k: int| q <= k < WORK ==> rem[k] == 0,
            forall|k: int| 0 <= k < j ==> z[k] == 0,
            total == value(z,8)*dv+value(rem,q as int)*weight(j as int)+value(a,j as int),
        decreases j,
    ))]
    while j > 0 {
        j -= 1;
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost (z0, rem0) = (z, rem); }
        (z[j], rem) = digit(rem, a[j], &b, v, q);
        #[cfg(verus_keep_ghost)]
        proof! {
            loops::replaced(z0,z,j as int,8);
            loops::loop_step(total,value(z0,8),dv,value(rem0,q as int),a[j as int] as int,
                value(a,j as int),z[j as int] as int,value(rem,q as int),weight(j as int));
        }
    }
    let tail = length(&rem) != 0;
    #[cfg(verus_keep_ghost)]
    proof! {
        math::bounded(rem,q as int);
        loops::loop_end(total,n,value(z,8),d,dv,value(rem,q as int),weight(0),value(a,0),two(s as int));
        sums::whole_remainder(rem,q as int,n%d,two(s as int),tail);
    }
    (z, tail)
}
