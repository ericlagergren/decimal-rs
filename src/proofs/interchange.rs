//! A raw-word specification independent of Format and the codec's masks.
//! Literal field positions and quantum limits keep changes to Format visible.

use crate::{Bid32, Bid64, Bid96, Bid128, Bits96, Kind};

/// Check the numerical fields, special classifications and exact canonical
/// word. A round trip alone could miss reciprocal encoder/decoder bugs.
macro_rules! bid {
    (@bits Bid96,$n:expr)=>{Bits96::low($n)};
    (@bits $name:ident,$n:expr)=>{$n};
    ($proof:ident, $decimal:ident, $bits:ty, $w:literal, $p:literal, $min:literal, $max:literal) => {
        #[kani::proof]
        #[kani::unwind(16)]
        fn $proof() {
            let raw: $bits = kani::any();
            kani::assume(raw.leading_zeros() >= <$bits>::BITS - 8*size_of::<$decimal>() as u32);
            let x = <$decimal>::from_bits(bid!(@bits $decimal,raw));
            let f = x.fields();
            let sign = (1 as $bits) << (8*size_of::<$decimal>() - 1);
            let magnitude = raw % sign;
            let prefix = magnitude / (sign >> 5);
            let signal = sign >> 6;
            let limit = 10u128.pow($p);
            assert_eq!(x.to_bits(), bid!(@bits $decimal,raw));
            assert_eq!(f.neg, raw >= sign);
            assert_eq!(x.is_sign_negative(), f.neg);
            assert_eq!(x.is_finite(), prefix < 30);
            assert_eq!(x.is_infinite(), prefix == 30);
            assert_eq!(x.is_nan(), prefix == 31);
            assert_eq!(x.is_signaling(), prefix == 31 && raw & signal != 0);

            let canonical = if prefix < 30 {
                let base = (1 as $bits) << $w;
                // Subtract the steering prefix before splitting the fields.
                let (biased, coeff) = if magnitude >= 3 * (sign / 4) {
                    let rest = magnitude - 3 * (sign / 4);
                    (rest / (base / 4), base + rest % (base / 4))
                } else {
                    (magnitude / base, magnitude % base)
                };
                assert_eq!(f.kind, Kind::Finite);
                assert_eq!(f.exp, biased as i64 + $min);
                assert!(($min..=$max).contains(&f.exp));
                if (coeff as u128) < limit {
                    assert_eq!(f.coeff, coeff as u128);
                    raw
                } else {
                    // Redundant encodings keep both the sign and the quantum.
                    assert_eq!(f.coeff, 0);
                    (raw & sign) + biased * base
                }
            } else {
                assert_eq!(f.exp, 0);
                if prefix == 30 {
                    assert_eq!(f.kind, Kind::Infinite);
                    assert_eq!(f.coeff, 0);
                    raw & !(2 * signal - 1)
                } else {
                    let payload = raw % (1 << ($w - 3));
                    let valid = (payload as u128) < limit / 10;
                    let kind = if raw & signal != 0 {
                        Kind::Signaling
                    } else {
                        Kind::Quiet
                    };
                    assert_eq!(f.kind, kind);
                    assert_eq!(f.coeff, if valid { payload as u128 } else { 0 });
                    (raw & !(signal - 1)) + if valid { payload } else { 0 }
                }
            };
            assert_eq!(x.is_zero(), prefix < 30 && f.coeff == 0);
            let y = x.canonical();
            assert_eq!(y.to_bits(), bid!(@bits $decimal,canonical));
            assert_eq!(x.is_canonical(), raw == canonical);
            assert!(y.is_canonical());
            let g = y.fields();
            assert_eq!(g.neg, f.neg);
            assert_eq!(g.kind, f.kind);
            assert_eq!(g.exp, f.exp);
            assert_eq!(g.coeff, f.coeff);
        }
    };
}

bid!(bid32, Bid32, u32, 23, 7, -101, 90);
bid!(bid64, Bid64, u64, 53, 16, -398, 369);
bid!(bid96, Bid96, u128, 83, 25, -1559, 1512);
bid!(bid128, Bid128, u128, 113, 34, -6176, 6111);
