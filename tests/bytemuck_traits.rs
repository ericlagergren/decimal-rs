//! Every bit pattern of a `Pod` type is a value, so slices cast both ways.

use bytemuck::{NoUninit, Pod, Zeroable};
use decimal::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Bits96, Compact64, DotNetDecimal, Dpd, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256,
};

fn cast<T: Pod + ToString>(size: usize) {
    for byte in [0, 0x55, 0x7f, 0x80, 0xff] {
        let bytes = vec![byte; 3 * size];
        let values: Vec<T> = bytes
            .chunks(size)
            .map(bytemuck::pod_read_unaligned)
            .collect();
        assert_eq!(values.len(), 3);
        assert_eq!(bytemuck::cast_slice::<T, u8>(&values), bytes);
        // All of these are valid numbers, infinities or NaNs.
        assert!(!values[0].to_string().is_empty());
    }
}

#[test]
fn all_patterns() {
    cast::<Bid32>(4);
    cast::<Bid64>(8);
    cast::<Bid96>(12);
    cast::<Bid128>(16);
    cast::<Bid256>(32);
    cast::<Dpd32>(4);
    cast::<Dpd64>(8);
    cast::<Dpd96>(12);
    cast::<Dpd128>(16);
    cast::<Dpd256>(32);
    cast::<Fixed32<2>>(4);
    cast::<Fixed64<-3>>(8);
    cast::<Fixed96<28>>(12);
    cast::<Fixed128<2>>(16);
    cast::<Fixed256<2>>(32);
    cast::<Compact64>(8);
}

#[test]
fn columns() {
    let raw = [-150i128, 0, i128::MAX];
    let column: &[Fixed128<2>] = bytemuck::cast_slice(&raw);
    assert_eq!(column[0].to_string(), "-1.50");
    assert_eq!(bytemuck::cast_slice::<_, i128>(column), raw);
    let words = [Bid64::ONE.to_bits(); 2];
    assert_eq!(bytemuck::cast_slice::<u64, Bid64>(&words), [Bid64::ONE; 2]);
    let raw: Dpd<Bits96> = Zeroable::zeroed();
    assert_eq!(bytemuck::bytes_of(&raw), [0; 12]);
}

/// Some words are not a valid scale, so only the checked constructor reads them.
#[test]
fn restricted_words() {
    fn check<T: NoUninit + Zeroable>() {}
    check::<DotNetDecimal>();
    assert_eq!(
        bytemuck::cast::<_, [u32; 4]>(DotNetDecimal::MIN),
        DotNetDecimal::MIN.to_bits()
    );
}
