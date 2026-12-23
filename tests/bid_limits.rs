//! Raw BID words at the two different coefficient cutoffs.

use decimal::{Bid32, Bid64, Bid128};

#[test]
fn finite_coefficient_limit_preserves_sign_and_quantum() {
    macro_rules! check {
        ($t:ty, $word:ty, $w:literal, $max_e:literal) => {{
            let sign = (1 as $word) << (<$word>::BITS - 1);
            let steering = 3 * (sign >> 2);
            let implicit = (1 as $word) << $w;
            let max = <$t>::MAX_COEFFICIENT;
            for s in [0, sign] {
                for exp in [0, 1, $max_e as $word] {
                    let zero = s | (exp << $w);
                    for m in [max, max + 1, max + 2, implicit] {
                        // Decimal128 crosses the limit before the steering field.
                        let raw = if m >= implicit {
                            s | steering | (exp << ($w - 2)) | (m - implicit)
                        } else {
                            zero | m
                        };
                        let x = <$t>::from_bits(raw);
                        let expected = if m > max { zero } else { raw };
                        assert_eq!(x.to_bits(), raw);
                        assert_eq!(x.to_bid_bits(), expected);
                        assert_eq!(x.is_zero(), m > max);
                        assert_eq!(x.is_canonical(), m <= max);
                        assert_eq!(<$t>::from_dpd_bits(x.to_dpd_bits()).to_bits(), expected);
                    }
                }
            }
        }};
    }
    check!(Bid32, u32, 23, 191);
    check!(Bid64, u64, 53, 767);
    check!(Bid128, u128, 113, 12287);
}

#[test]
fn nan_limit_uses_one_fewer_digit() {
    macro_rules! check {
        ($t:ty, $word:ty, $digits:literal) => {{
            let limit = (10 as $word).pow($digits);
            let reserved = (1 as $word) << (<$word>::BITS - 8);
            for prefix in [<$t>::NAN, <$t>::SNAN, -<$t>::NAN, -<$t>::SNAN] {
                for payload in [limit - 1, limit, limit + 1] {
                    let raw = prefix.to_bits() | reserved | payload;
                    let expected = prefix.to_bits() | if payload < limit { payload } else { 0 };
                    let x = <$t>::from_bits(raw);
                    assert_eq!(x.to_bits(), raw);
                    assert_eq!(x.to_bid_bits(), expected);
                    assert_eq!(x.is_signaling(), prefix.is_signaling());
                    assert_eq!(<$t>::from_dpd_bits(x.to_dpd_bits()).to_bits(), expected);
                }
            }
        }};
    }
    check!(Bid32, u32, 6);
    check!(Bid64, u64, 15);
    check!(Bid128, u128, 33);
}
