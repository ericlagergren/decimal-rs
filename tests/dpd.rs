//! Compare canonical DPD and decoded values with decNumber.

use std::{
    env, fs,
    io::{BufRead, BufReader},
};

use decimal::{Dpd, Dpd32, Dpd64, Dpd128, d32, d64, d128};

#[test]
#[ignore = "requires decNumber DPD data"]
fn dpd() {
    let file = fs::File::open(env::var("DPD").unwrap()).unwrap();
    let mut count = 0;
    for line in BufReader::new(file).lines() {
        let line = line.unwrap();
        let mut fields = line.split_ascii_whitespace();
        let width = fields.next().unwrap();
        let raw = fields.next().unwrap();
        let canonical = fields.next().unwrap();
        let text = fields.next().unwrap();
        macro_rules! check {
            ($word:ty, $decimal:ty, $numeric:ty) => {{
                let bits = Dpd(<$word>::from_str_radix(raw, 16).unwrap());
                let expected = <$word>::from_str_radix(canonical, 16).unwrap();
                let value = bits.decode();
                let x = bits.numeric();
                assert_eq!(x.to_bits(), bits.0, "{line}");
                assert_eq!(x.canonical().to_bits(), expected, "{line}");
                assert_eq!(x.is_canonical(), bits.0 == expected, "{line}");
                assert_eq!(
                    text.parse::<$numeric>().unwrap().to_bits(),
                    expected,
                    "{line}"
                );
                assert_eq!(x.to_bid_bits(), value.to_bits(), "{line}");
                assert_eq!(bits.canonical().0, expected, "{line}");
                assert_eq!(bits.is_canonical(), bits.0 == expected, "{line}");
                // Compare BID encodings, including sign and quantum. This also
                // accepts decNumber spelling a zero payload as sNaN0.
                let parsed = text.parse::<$decimal>().unwrap();
                assert_eq!(value.to_bits(), parsed.to_bits(), "{line}");
            }};
        }
        match width {
            "32" => check!(u32, d32, Dpd32),
            "64" => check!(u64, d64, Dpd64),
            "128" => check!(u128, d128, Dpd128),
            _ => panic!("unknown width {width}"),
        }
        count += 1;
    }
    assert_eq!(count, 64 * (2 + 5 + 11) * 1024);
    eprintln!("{count} DPD comparisons");
}
