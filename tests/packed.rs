//! Digit and sign nibbles of packed decimal fields.

use decimal::{ConversionError as Error, Fixed64, Numeric, PackedDecimal, Scaled256, d128};

#[test]
fn documented_fields() -> Result<(), Error> {
    // PIC S9(4), 9(4) and S9(5). An unsigned field ends in F.
    for (field, n, bytes) in [
        (PackedDecimal::signed(4, 0)?, 1234, [0x01, 0x23, 0x4c]),
        (PackedDecimal::signed(4, 0)?, -1234, [0x01, 0x23, 0x4d]),
        (PackedDecimal::unsigned(4, 0)?, 1234, [0x01, 0x23, 0x4f]),
        (PackedDecimal::signed(5, 0)?, -12345, [0x12, 0x34, 0x5d]),
    ] {
        let mut out = [0xaa; 3];
        field.write(&Fixed64::<0>::from_raw(n), &mut out)?;
        assert_eq!(out, bytes);
        assert_eq!(field.read(&bytes)?, Scaled256::from_i128(n.into(), 0));
    }
    Ok(())
}

#[test]
fn every_byte() -> Result<(), Error> {
    let (signed, unsigned) = (PackedDecimal::signed(1, 0)?, PackedDecimal::unsigned(1, 0)?);
    assert_eq!(signed.width(), 1);
    for byte in 0..=u8::MAX {
        let digit = i128::from(byte >> 4);
        let expected = match byte & 15 {
            _ if digit > 9 => Err(Error::Invalid),
            10 | 12 | 14 | 15 => Ok(digit),
            11 | 13 => Ok(-digit),
            _ => Err(Error::Invalid),
        };
        let expected = expected.map(|n| Scaled256::from_i128(n, 0));
        assert_eq!(signed.read(&[byte]), expected);
        let negative = matches!(byte & 15, 11 | 13);
        assert_eq!(
            unsigned.read(&[byte]),
            if negative {
                Err(Error::Invalid)
            } else {
                expected
            }
        );
    }
    // Two digits leave the first nibble unused.
    let field = PackedDecimal::signed(2, 0)?;
    assert_eq!(field.read(&[0x10, 0x0c]), Err(Error::Invalid));
    // Blank, zeroed and short fields.
    let field = PackedDecimal::signed(5, 2)?;
    for bytes in [&[0x40; 3][..], &[0; 3], &[0x0c], &[], &[0, 0, 0, 0x0c]] {
        assert_eq!(field.read(bytes), Err(Error::Invalid));
    }
    Ok(())
}

#[test]
fn every_precision() -> Result<(), Error> {
    for p in 1..=76u8 {
        for scale in [-3, 0, 2, 80] {
            let field = PackedDecimal::signed(p, scale)?;
            let digits: String = "9876543210".chars().cycle().take(p.into()).collect();
            for sign in ["", "-"] {
                let x: Scaled256 = format!("{sign}{digits}E{}", -scale).parse().unwrap();
                let mut out = vec![0; field.width()];
                field.write(&x, &mut out)?;
                let hex: String = out.iter().map(|b| format!("{b:02x}")).collect();
                let last = if sign.is_empty() { 'c' } else { 'd' };
                assert_eq!(
                    hex,
                    format!("{}{digits}{last}", if p % 2 == 0 { "0" } else { "" })
                );
                let y = field.read(&out)?;
                assert_eq!((y, y.scale()), (x, scale));
            }
        }
    }
    for p in [0, 77, u8::MAX] {
        assert_eq!(PackedDecimal::signed(p, 0), Err(Error::Invalid));
    }
    Ok(())
}

#[test]
fn rejected_values() -> Result<(), Error> {
    let field = PackedDecimal::signed(3, 2)?;
    let mut out = [0xaa; 2];
    assert_eq!(
        field.write(&Fixed64::<3>::from_raw(1), &mut out),
        Err(Error::Inexact)
    );
    assert_eq!(
        field.write(&Fixed64::<2>::from_raw(1000), &mut out),
        Err(Error::Range)
    );
    assert_eq!(field.write(&d128::NAN, &mut out), Err(Error::NonFinite));
    assert_eq!(field.write(&d128::ONE, &mut [0; 3]), Err(Error::Invalid));
    let unsigned = PackedDecimal::unsigned(3, 2)?;
    let x = Numeric::<3, 2>::from_i128(-1)?;
    assert_eq!(unsigned.write(&x, &mut out), Err(Error::Range));
    assert_eq!(out, [0xaa; 2]);
    // Negative zero has no separate value.
    assert_eq!(field.read(&[0, 0x0d])?.to_string(), "0.00");
    field.write(&"-0.0".parse::<d128>().unwrap(), &mut out)?;
    assert_eq!(out, [0, 0x0c]);
    Ok(())
}
