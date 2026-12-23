//! Exercise packing across every declet and each decimal group boundary.

use decimal::{Bid32, Bid64, Bid128, Dpd32, Dpd64, Dpd128};

#[test]
fn every_declet_at_each_position() {
    macro_rules! check {
        ($bid:ty, $dpd:ty, $word:ty) => {{
            // With a zero biased exponent and leading digit, the raw BID
            // word is the coefficient. The DPD word has only a tail.
            for pos in 0..(<$bid>::DIGITS / 3) as u32 {
                let scale = (1000 as $word).pow(pos);
                for n in 0..1000u32 {
                    let raw = n as $word * scale;
                    let expected = (Bid32::from_bits(n).to_dpd_bits() as $word) << (10 * pos);
                    let dpd = <$bid>::from_bits(raw).to_dpd_bits();
                    assert_eq!(dpd, expected, "position {pos}, declet {n}");
                    assert_eq!(<$dpd>::from_bits(dpd).to_bid_bits(), raw);
                }
            }
            let tail = "9".repeat(<$bid>::DIGITS - 1);
            for s in [
                format!("-7{tail}"),
                format!("8{tail}"),
                format!("9{tail}"),
                format!("-sNaN{tail}"),
                format!("NaN{tail}"),
            ] {
                let b = s.parse::<$bid>().unwrap();
                let d = <$dpd>::from_bid_bits(b.to_bits());
                assert_eq!(d.to_bid_bits(), b.to_bits(), "{s}");
                assert!(d.is_canonical());
            }
        }};
    }
    check!(Bid32, Dpd32, u32);
    check!(Bid64, Dpd64, u64);
    check!(Bid128, Dpd128, u128);
}

#[test]
fn split_boundaries() {
    const RAW: u128 = Bid128::from_bits(1_000_000_000_000_000_000).to_dpd_bits();
    assert_eq!(RAW, 1 << 60);
    for k in [6, 9, 15, 18, 27, 33] {
        let power = 10u128.pow(k);
        for raw in [power - 1, power, power + 1] {
            let b = Bid128::from_bits(raw);
            let d = Dpd128::from_bid_bits(raw);
            assert_eq!(d.to_bid_bits(), b.to_bits());
            assert!(d.is_canonical());
        }
    }
}
