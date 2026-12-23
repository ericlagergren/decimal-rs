//! Physical values are signed, scaled and ordered according to the schema.
use decimal::{
    ArrowDecimal,
    ByteOrder::{Big, Little},
    ConversionError as Error, Numeric, Scaled256 as D,
};

#[test]
fn schema_and_endianness() -> Result<(), Error> {
    for (w, p) in [(4, 9), (8, 18), (16, 38), (32, 76)] {
        assert_eq!(ArrowDecimal::new(w, p + 1, 0, Little), Err(Error::Invalid));
        for order in [Big, Little] {
            let codec = ArrowDecimal::new(w, p, -2, order)?;
            let mut buf = vec![0; usize::from(w)];
            codec.write(&D::from_i128(-257, -2), &mut buf)?;
            let mut expected = vec![255; usize::from(w)];
            expected[1] = 254;
            if order == Big {
                expected.reverse()
            }
            assert_eq!(buf, expected);
            let x = codec.read(&buf)?;
            assert_eq!((x.raw(), x.scale()), (D::from_i128(-257, 0).raw(), -2));
            let max = "9".repeat(usize::from(p)) + "E2";
            let n = max.parse::<D>()?;
            codec.write(&n, &mut buf)?;
            assert_eq!(codec.read(&buf)?, n);
        }
    }
    assert!(ArrowDecimal::new(12, 1, 0, Little).is_err());
    assert!(ArrowDecimal::new(4, 0, 0, Big).is_err());
    Ok(())
}
#[test]
fn exact_and_transactional() -> Result<(), Error> {
    let c = ArrowDecimal::new(4, 3, 2, Little)?;
    let mut buf = [0xaa; 4];
    assert_eq!(c.write(&Numeric::<5, 2>::MAX, &mut buf), Err(Error::Range));
    assert_eq!(c.write(&D::from_i128(1, 3), &mut buf), Err(Error::Inexact));
    assert_eq!(buf, [0xaa; 4]);
    assert_eq!(c.read(&1000i32.to_le_bytes()), Err(Error::Range));
    assert_eq!(c.read(&[0; 3]), Err(Error::Invalid));
    c.write(&D::from_i128(1230, 3), &mut buf)?;
    assert_eq!(buf, [123, 0, 0, 0]);
    Ok(())
}
