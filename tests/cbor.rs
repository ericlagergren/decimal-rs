//! CBOR tag 4 and large signed mantissas.
use decimal::{
    ConversionError as Error, Scaled256 as D, read_cbor_decimal as read,
    write_cbor_decimal as write,
};

#[test]
fn decimal_fraction() -> Result<(), Error> {
    let mut buf = [0; 42];
    let freezing = [0xc4, 0x82, 0x21, 0x19, 0x6a, 0xb3];
    assert_eq!(write(&D::from_i128(27315, 2), &mut buf)?, freezing);
    assert_eq!(read(&freezing)?, D::from_i128(27315, 2));
    assert_eq!(
        write(&D::from_i128(-25, -1), &mut buf)?,
        [0xc4, 0x82, 1, 0x38, 24]
    );
    for x in [
        D::ZERO,
        D::MIN,
        D::MAX,
        D::from_i128(-1, i32::MAX),
        D::from_i128(0, i32::MIN),
        D::from_i128(1 << 64, 0),
        D::from_i128(-(1 << 64), 0),
        D::from_i128(-(1 << 64) - 1, 4),
    ] {
        let bytes = write(&x, &mut buf)?;
        let y = read(bytes)?;
        assert_eq!((x.raw(), x.scale()), (y.raw(), y.scale()));
        for n in 0..bytes.len() {
            assert!(read(&bytes[..n]).is_err());
        }
    }
    let mut short = [0xaa; 41];
    assert_eq!(write(&D::MIN, &mut short), Err(Error::Invalid));
    assert_eq!(short, [0xaa; 41]);
    Ok(())
}
#[test]
fn malformed() {
    for bytes in [
        &[0xc5, 0x82, 0, 0][..],
        &[0xc4, 0x81, 0],
        &[0xc4, 0x82, 0, 0, 0],
        &[0xc4, 0x82, 0, 0xc2, 0x41],
        &[0xc4, 0x82, 0xc2, 0x40, 0],
        &[0xc4, 0x9f, 0, 0, 0xff],
    ] {
        assert!(read(bytes).is_err());
    }
    let mut large = vec![0xc4, 0x82, 0, 0xc2, 0x58, 32, 0x80];
    large.resize(38, 0);
    assert_eq!(read(&large), Err(Error::Range));
}
