//! Schoolbook products. Verus checks this file for every limb count.
#![expect(
    clippy::indexing_slicing,
    reason = "Verus checks every index in this file"
)]

#[cfg(verus_keep_ghost)]
use vstd::{
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecEuclideanMod, SpecMul, SpecOrd, SpecSub, int, proof, proof_decl, verus_spec,
    },
};

#[cfg(verus_keep_ghost)]
use crate::{
    limb_loops::{self as loops, limb, whole},
    limb_steps::{self as math, value, weight},
};

/// Exact product.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 2*N <= usize::MAX,
    ensures whole(z.0,z.1) == value(a,N as int)*value(b,N as int),
))]
pub(crate) const fn mul<const N: usize>(a: [u64; N], b: [u64; N]) -> ([u64; N], [u64; N]) {
    let (mut lo, mut hi) = ([0; N], [0; N]);
    let mut i = 0;
    #[cfg(verus_keep_ghost)]
    proof! { math::zeros(lo,0,N as int); math::zeros(hi,0,N as int); }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= N, 2*N <= usize::MAX,
            whole(lo,hi) == value(a,N as int)*value(b,i as int),
            forall|k: int| i <= k < N ==> hi[k] == 0,
        decreases N-i,
    ))]
    while i < N {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost total = whole(lo,hi); }
        let (mut c, mut j) = (0u64, 0);
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant i < N, j <= N, 2*N <= usize::MAX,
                whole(lo,hi)+c*weight(i+j) == total+(value(a,j as int)*b[i as int])*weight(i as int),
                forall|k: int| i <= k < N ==> hi[k] == 0,
            decreases N-j,
        ))]
        while j < N {
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost (lo0, hi0, c0) = (lo, hi, c); }
            let k = i + j;
            let old = if k < N { lo[k] } else { hi[k - N] };
            #[cfg(verus_keep_ghost)]
            proof! { loops::columns_fit(a[j as int] as int,b[i as int] as int,old as int,c as int); }
            let t = a[j] as u128 * b[i] as u128 + old as u128 + c as u128;
            if k < N {
                lo[k] = t as u64;
            } else {
                hi[k - N] = t as u64;
            }
            c = (t >> 64) as u64;
            #[cfg(verus_keep_ghost)]
            proof! {
                math::halves(t);
                loops::replaced_whole(lo0,hi0,lo,hi,k as int);
                loops::weights(i as int,j as int);
                loops::product_step(whole(lo0,hi0),whole(lo,hi),c0 as int,c as int,old as int,
                    limb(lo,hi,k as int),a[j as int] as int,b[i as int] as int,weight(k as int),weight(k+1),
                    value(a,j as int),weight(j as int),weight(i as int),total);
            }
            j += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost hi0 = hi; }
        hi[i] = c;
        #[cfg(verus_keep_ghost)]
        proof! {
            loops::replaced_whole(lo,hi0,lo,hi,i+N);
            loops::product_row(value(a,N as int),value(b,i as int),b[i as int] as int,weight(i as int));
        }
        i += 1;
    }
    (lo, hi)
}

/// Product modulo 2^(64 N).
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 2*N <= usize::MAX,
    ensures value(z,N as int) == (value(a,N as int)*value(b,N as int))%weight(N as int),
))]
pub(crate) const fn mul_low<const N: usize>(a: [u64; N], b: [u64; N]) -> [u64; N] {
    let (mut z, mut i) = ([0; N], 0);
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        math::zeros(z,0,N as int);
        let ghost mut high = 0int;
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= N, 2*N <= usize::MAX,
            value(a,N as int)*value(b,i as int) == value(z,N as int)+high*weight(N as int),
        decreases N-i,
    ))]
    while i < N {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost total = value(z,N as int); }
        let (mut c, mut j) = (0u64, 0);
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant i < N, i+j <= N, 2*N <= usize::MAX,
                value(z,N as int)+c*weight(i+j) == total+(value(a,j as int)*b[i as int])*weight(i as int),
            decreases N-j,
        ))]
        while i + j < N {
            #[cfg(verus_keep_ghost)]
            proof_decl! {
                let ghost (z0, c0, old, k) = (z, c, z[i+j], i+j);
                loops::columns_fit(a[j as int] as int,b[i as int] as int,old as int,c as int);
            }
            let t = a[j] as u128 * b[i] as u128 + z[i + j] as u128 + c as u128;
            z[i + j] = t as u64;
            c = (t >> 64) as u64;
            #[cfg(verus_keep_ghost)]
            proof! {
                math::halves(t);
                loops::replaced(z0,z,k,N as int);
                loops::weights(i as int,j as int);
                loops::product_step(value(z0,N as int),value(z,N as int),c0 as int,c as int,old as int,
                    z[k] as int,a[j as int] as int,b[i as int] as int,weight(k),weight(k+1),
                    value(a,j as int),weight(j as int),weight(i as int),total);
            }
            j += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            loops::weights(i as int,j as int);
            let rest = loops::dropped(a,j as int);
            high = loops::truncated_row(value(a,N as int),value(b,i as int),b[i as int] as int,weight(i as int),
                total,value(z,N as int),c as int,high,rest,value(a,j as int),weight(j as int),weight(N as int));
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        math::bounded(z,N as int);
        loops::remainder_of(value(a,N as int)*value(b,N as int),value(z,N as int),high,weight(N as int));
    }
    z
}
