//! Check every operation that packs or unpacks a word against the reference.

use core::cmp::Ordering;

use super::{decode, encode};
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Bits256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Kind,
    Rounding,
    dpd::{DECODE, ENCODE},
    interchange::{
        Fields, kernel,
        reference::{Number, Word},
    },
};

fn small(x: u64) -> Bits256 {
    Bits256::from(x)
}

/// Decoded fields in the form of the reference.
fn number(x: Fields) -> Number {
    let (neg, coeff) = (x.neg, x.coeff);
    match x.kind {
        Kind::Finite => Number::finite(neg, coeff, x.exp),
        Kind::Infinite => Number::Infinite { neg },
        Kind::Quiet | Kind::Signaling => Number::Nan {
            neg,
            signaling: x.kind == Kind::Signaling,
            payload: coeff,
        },
    }
}

fn mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let x = (*state ^ (*state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Check one type. The other one has the same width.
macro_rules! check {
    ($t:ident, $other:ident, $layout:ident, $n:literal) => {{
        type Layout = kernel::$layout;
        const DPD: bool = <$t as Word>::DPD;
        let model = $t::model();
        let k = size_of::<$t>() * 8;
        let mut state = k as u64;
        // The largest coefficients and payloads, and those just above.
        let limit = model.nines() + small(1);
        let near = [limit, limit / small(10)].map(|x| [x - small(1), x, x + small(1)]);
        let near = near.as_flattened();
        // Without optimization, spread the samples over the exponents.
        let (samples, step) = if cfg!(debug_assertions) {
            (15, 5)
        } else {
            (200, 1)
        };
        let mask = (small(1) << (k - 12)) - small(1);
        // All of the sign, the combination field, the signaling bit and the
        // leading bits of the exponent. Decimal32 has only two others.
        for lead in 0..4096u64 {
            for i in (lead as usize % step..samples).step_by(step) {
                let low = match i {
                    0 => Bits256::ZERO,
                    1 => mask,
                    2..8 => *near.get(i - 2).unwrap(),
                    _ => {
                        let limbs = core::array::from_fn(|_| mix(&mut state));
                        // Leave some coefficients short.
                        Bits256::from_limbs(limbs) >> (i % 4 * k / 4)
                    }
                };
                let bits = (small(lead) << (k - 12)) + (low & mask);
                let want = model.decode(bits, DPD);
                let x = $t::from_raw(bits);
                assert_eq!(number(x.fields().into()), want, "{bits:x}");

                let same = model.encode(want, DPD);
                let [bid, dpd] = [false, true].map(|dpd| model.encode(want, dpd));
                assert_eq!(x.canonical().raw(), same, "{bits:x}");
                assert_eq!(x.is_canonical(), bits == same, "{bits:x}");
                let raw = |x| <$t>::from_bits(x).raw();
                assert_eq!(raw(x.to_bid_bits()), bid, "{bits:x}");
                assert_eq!(raw(x.to_dpd_bits()), dpd, "{bits:x}");
                let z = $other::from(x);
                assert_eq!(raw(z.to_bid_bits()), bid, "{bits:x}");
                assert_eq!($t::from(z).raw(), same, "{bits:x}");
                let [bid, dpd] =
                    [false, true].map(|dpd| model.encode(model.decode(bits, dpd), DPD));
                assert_eq!($t::from_bid_bits(x.to_bits()).raw(), bid, "{bits:x}");
                assert_eq!($t::from_dpd_bits(x.to_bits()).raw(), dpd, "{bits:x}");

                // Finite numbers must pass through the entries of the kernel.
                let limbs: [u64; $n] = *bits.as_limbs().first_chunk().unwrap();
                match decode::<Layout, $n>((limbs, DPD)) {
                    Some(x) => {
                        let m = Bits256::from_limbs_slice(&x.coeff);
                        let z = Number::finite(x.neg, m, x.exp + model.etiny());
                        assert_eq!(z, want, "{bits:x}");
                        let again = encode::<Layout, $n>(x, DPD);
                        assert_eq!(Bits256::from_limbs_slice(&again), same, "{bits:x}");
                    }
                    None => assert!(!matches!(want, Number::Finite { .. }), "{bits:x}"),
                }
            }
        }
    }};
}

macro_rules! widths {
    ($($name:ident: $bid:ident $dpd:ident $layout:ident $n:literal;)+) => {$(
        #[test]
        fn $name() {
            check!($bid, $dpd, $layout, $n);
            check!($dpd, $bid, $layout, $n);
        }
    )+};
}
widths! {
    words32: Bid32 Dpd32 K32 1;
    words64: Bid64 Dpd64 K64 1;
    words96: Bid96 Dpd96 K96 2;
    words128: Bid128 Dpd128 K128 2;
    words256: Bid256 Dpd256 K256 4;
}

/// Special values and transcoding are constant-evaluable at every width.
#[test]
fn constants() {
    macro_rules! constant {
        ($bid:ident $dpd:ident) => {{
            const NAN: $dpd = $dpd::SNAN.with_sign(true);
            const BID: $bid = $bid::from_dpd_bits(NAN.to_bits());
            const DPD: $dpd = $dpd::from_bid_bits($bid::MIN.to_bits());
            const INFINITE: $dpd = $dpd::from_bid_bits($bid::NEG_INFINITY.to_bits());
            assert_eq!(BID.to_bits(), $bid::SNAN.with_sign(true).to_bits());
            assert_eq!(DPD.to_bits(), $dpd::MIN.to_bits());
            assert_eq!(INFINITE.to_bits(), $dpd::NEG_INFINITY.to_bits());
        }};
    }
    constant!(Bid32 Dpd32);
    constant!(Bid64 Dpd64);
    constant!(Bid96 Dpd96);
    constant!(Bid128 Dpd128);
    constant!(Bid256 Dpd256);
}

/// Check each declet, then every encoder and decoder of the format.
#[test]
fn dpd_groups_match_ruint() {
    let mut values = std::vec![Bits256::ZERO, Fields::MAX];
    for k in 0..70 {
        let ten = small(10).pow(small(k));
        values.extend([ten - small(1), ten, ten + small(1), Fields::MAX / ten]);
        values.push(Fields::MAX / small(7) / ten);
    }
    for m in values {
        for kind in [Kind::Finite, Kind::Quiet] {
            let (mut rest, lead) = (m, m / small(10).pow(small(69)));
            if kind != Kind::Finite && !lead.is_zero() {
                continue;
            }
            let x = Dpd256::encode(Fields {
                kind,
                ..Fields::new(true, m, 0)
            });
            for i in 0..23 {
                let group = (rest % small(1000)).to::<usize>();
                let declet: Bits256 = (x.to_bits() >> (10 * i)) & small(1023);
                let declet = declet.to::<usize>();
                assert_eq!(declet, usize::from(*ENCODE.get(group).unwrap()), "{m} {i}");
                assert_eq!(usize::from(*DECODE.get(declet).unwrap()), group);
                rest /= small(1000);
            }
            assert_eq!(rest, lead, "{m}");
            let y = x.fields();
            assert_eq!((y.neg, y.kind, y.exp, y.coeff), (true, kind, 0, m));
            if kind != Kind::Finite {
                continue;
            }
            // Multiplication by one uses the encoder of the kernel.
            let (z, flags) = x.mul_round(Dpd256::ONE, Rounding::HalfEven);
            assert!(flags.is_empty());
            assert_eq!(z.to_bits(), x.to_bits(), "{m}");
            assert_eq!(x.total_cmp(&z), Ordering::Equal);
        }
    }
}
