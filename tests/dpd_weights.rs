//! Verify every positional weight with a single-declet reference. The
//! decimal32 decoder keeps its original two-declet implementation.

use decimal::{Bid64, Bid128, Dpd32, Dpd64, Dpd128};

#[test]
fn every_weight_including_aliases() {
    macro_rules! check {
        ($bid:ty,$dpd:ty,$word:ty) => {{
            let lanes = <$dpd>::DIGITS / 3;
            let tail: $word = (1 << (lanes * 10)) - 1;
            for i in 0..lanes {
                let scale = (1000 as $word).pow(i as u32);
                let shift = i * 10;
                for d in 0..1024u32 {
                    // With biased exponent zero and leading digit zero,
                    // both BID coefficients fit the ordinary field.
                    let n = Dpd32::from_bits(d).to_bid_bits() as $word;
                    let bits = (d as $word) << shift;
                    let ones = tail ^ (1023 << shift);
                    let nines = (1000 as $word).pow(lanes as u32) - 1;
                    for (raw, want) in [(bits, n * scale), (ones | bits, nines - (999 - n) * scale)]
                    {
                        let value = <$dpd>::from_bits(raw);
                        assert_eq!(value.to_bid_bits(), want, "lane {i}, declet {d}");
                        assert_eq!((-value).to_bid_bits(), (-<$bid>::from_bits(want)).to_bits());
                    }
                }
            }
        }};
    }
    check!(Bid64, Dpd64, u64);
    check!(Bid128, Dpd128, u128);
}

#[test]
fn leading_digit_and_diagnostic() {
    const MAX_TAIL: u128 = Dpd128::from_bits((1 << 110) - 1).to_bid_bits();
    assert_eq!(MAX_TAIL, 10u128.pow(33) - 1);
    macro_rules! check {
        ($bid:ty,$dpd:ty) => {{
            let tail = "987654321012345678909876543210987";
            let tail: String = tail.chars().take(<$dpd>::DIGITS - 1).collect();
            for prefix in ["7", "-8", "9", "NaN", "-sNaN"] {
                let s = format!("{prefix}{tail}");
                let b = s.parse::<$bid>().unwrap();
                let d = <$dpd>::from_bid_bits(b.to_bits());
                assert_eq!(d.to_bid_bits(), b.to_bits(), "{s}");
            }
        }};
    }
    check!(Bid64, Dpd64);
    check!(Bid128, Dpd128);
}
