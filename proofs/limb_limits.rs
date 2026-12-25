//! The tables of every layout meet the requirements of the rounded sums and
//! products.
use vstd::{
    prelude::{SpecAdd, SpecMul, SpecOrd, SpecSub, View, int, verus},
    slice::SliceAdditionalSpecFns,
};

use super::proofs::{
    entries, entries_32, entries_64, entries_96, entries_128, entries_256, shape_32, shape_64,
    shape_96, shape_128, shape_256,
};
use crate::{
    kernel::{K32, K64, K96, K128, K256, Layout},
    limb_align::fits,
    limb_cuts::sound_near,
    limb_nearest::reaches,
    nearest::Limits,
};

verus! {
/// The limits that the interchange kernel builds from a layout.
pub(crate) open spec fn limits_of<'a, T: Layout<N>, const N: usize>(f: Limits<'a, N>) -> bool {
    f.p == T::P && f.top == T::TOP && f.ten@ == T::TEN@ && f.cut@ == T::CUT@ && f.limit == T::LIMIT
        && f.decade == T::DECADE
}

proof fn serves<'a, T: Layout<N>, const N: usize>(f: Limits<'a, N>, p: int, first: int, len: int)
    requires limits_of::<T,N>(f), entries::<T,N>(p,first,len), 1 <= T::P <= p, 2*p+3 <= len <= 155, 0 <= T::TOP <= 3145727,
    ensures fits(f),
{
    assert forall|k: int| 1 <= k < f.cut.len() implies sound_near(#[trigger] f.cut[k],k,p) by { assert(f.cut@[k] == T::CUT@[k]); }
    assert(reaches(f,p));
}

pub(crate) proof fn served<'a>(f32: Limits<'a, 1>, f64: Limits<'a, 1>, f96: Limits<'a, 2>, f128: Limits<'a, 2>,
    f256: Limits<'a, 4>)
    requires limits_of::<K32,1>(f32), limits_of::<K64,1>(f64), limits_of::<K96,2>(f96), limits_of::<K128,2>(f128),
        limits_of::<K256,4>(f256),
    ensures fits(f32), fits(f64), fits(f96), fits(f128), fits(f256),
{
    shape_32(); shape_64(); shape_96(); shape_128(); shape_256();
    entries_32(); entries_64(); entries_96(); entries_128(); entries_256();
    serves::<K32,1>(f32,16,7,39); serves::<K64,1>(f64,16,7,39); serves::<K96,2>(f96,34,25,78);
    serves::<K128,2>(f128,34,25,78); serves::<K256,4>(f256,70,70,155);
}
}
