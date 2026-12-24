//! Compare all fields with scalar Display, including every capacity boundary.
use core::fmt::Display;

use decimal::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, DecimalClassify, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96,
    Scaled128, Scaled256,
    batch::{FormatError, format},
};

fn check<T: DecimalClassify + Copy + Display>(values: &[T]) {
    let strings: Vec<_> = values.iter().map(ToString::to_string).collect();
    let text = strings.concat();
    let mut expected = vec![0];
    let mut total = 0;
    for s in strings {
        total += s.len();
        expected.push(total);
    }
    for capacity in 0..=text.len() + 1 {
        let mut bytes = vec![0xff; capacity + 2];
        let mut offsets = vec![usize::MAX; values.len() + 1];
        let r = format(values, &mut bytes[..capacity], &mut offsets);
        let index = expected.partition_point(|&n| n <= capacity) - 1;
        let written = expected[index];
        if index == values.len() {
            assert_eq!(r, Ok(text.len()));
        } else {
            assert_eq!(r, Err(FormatError::Capacity { index, written }));
        }
        assert_eq!(&bytes[..written], &text.as_bytes()[..written]);
        assert!(bytes[written..].iter().all(|&b| b == 0xff));
        assert_eq!(offsets[..=index], expected[..=index]);
        assert!(offsets[index + 1..].iter().all(|&i| i == usize::MAX));
    }
}

#[test]
fn every_capacity() {
    check::<Bid64>(&[]);
    macro_rules! finite {
        ($($t:ty),+) => {$(
            check(&["-0.01","0","123.40"].map(|s| <$t>::parse_exact(s).unwrap()));
        )+};
    }
    finite!(Fixed32<2>,Fixed64<2>,Fixed96<2>,Fixed128<2>,Fixed256<2>,Numeric<9,2>,
        Compact64,Scaled96,Scaled128,Scaled256,DotNetDecimal);
    macro_rules! ieee {
        ($($t:ty),+) => {$(
            check(&["-0.00","1e+30","-Infinity","NaN123","sNaN1"].map(|s| <$t>::parse_exact(s).unwrap()));
        )+};
    }
    ieee!(
        Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256
    );
}

#[test]
fn long_fields_and_staging_boundaries() {
    check(&[Fixed32::<125>::from_raw(-1)]);
    check(&[Fixed32::<126>::from_raw(-1)]);
    check(&[Fixed32::<-199>::from_raw(17), Fixed32::from_raw(-3)]);
    let mut bytes = [0x55; 4];
    let mut offsets = [9; 2];
    assert_eq!(
        format(&[Fixed32::<32767>::from_raw(1)], &mut bytes, &mut offsets),
        Err(FormatError::Capacity {
            index: 0,
            written: 0
        })
    );
    assert_eq!(bytes, [0x55; 4]);
    assert_eq!(offsets, [0, 9]);
}

#[test]
fn length_rejected_before_writing() {
    let mut bytes = [0x55; 16];
    for n in [0, 1, 3] {
        let mut offsets = vec![9; n];
        assert_eq!(
            format(&[Bid64::ONE], &mut bytes, &mut offsets),
            Err(FormatError::Length)
        );
        assert_eq!(offsets, vec![9; n]);
        assert_eq!(bytes, [0x55; 16]);
    }
}
