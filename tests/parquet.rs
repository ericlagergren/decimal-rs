//! Minimal signed payloads and Parquet physical type boundaries.
use decimal::{
    ConversionError as Error, ParquetDecimal as Codec,
    ParquetStorage::{Bytes, Fixed, Int32, Int64},
    Scaled256 as D,
};

#[test]
fn signed_lengths() -> Result<(), Error> {
    let codec = Codec::new(Bytes, 76, 2)?;
    let mut buf = [0; 32];
    for (n, expected) in [
        (0, &[0][..]),
        (127, &[127]),
        (128, &[0, 128]),
        (255, &[0, 255]),
        (-1, &[255]),
        (-128, &[128]),
        (-129, &[255, 127]),
        (-256, &[255, 0]),
    ] {
        let x = D::from_i128(n, 2);
        assert_eq!(codec.write(&x, &mut buf)?, expected);
        assert_eq!(codec.read(expected)?, x);
    }
    assert_eq!(codec.read(&[]), Err(Error::Invalid));
    assert_eq!(codec.read(&[0; 33]), Err(Error::Invalid));
    Ok(())
}
#[test]
fn schema() -> Result<(), Error> {
    assert!(Codec::new(Int32, 10, 0).is_err());
    assert!(Codec::new(Int64, 19, 0).is_err());
    assert!(Codec::new(Fixed(2), 5, 0).is_err());
    assert!(Codec::new(Bytes, 1, 2).is_err());
    let mut buf = [0; 32];
    let x = D::from_i128(-257, 2);
    for (kind, bytes) in [
        (Int32, &(-257i32).to_le_bytes()[..]),
        (Int64, &(-257i64).to_le_bytes()[..]),
        (Fixed(3), &[255, 254, 255][..]),
    ] {
        let codec = Codec::new(kind, 4, 2)?;
        assert_eq!(codec.write(&x, &mut buf)?, bytes);
        assert_eq!(codec.read(bytes)?, x);
        assert_eq!(codec.write(&x, &mut [0]), Err(Error::Invalid));
    }
    Ok(())
}
