//! Check both encodings against a separate reading of the interchange
//! formats. It works on 256-bit integers with literal field positions and
//! shares neither the layouts nor the declet tables with the codec.

use core::cmp::Ordering;

use super::{decode, encode};
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Bits96, Bits256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256,
    Kind, Rounding,
    dpd::{DECODE, ENCODE},
    interchange::{Fields, kernel},
};

/// Sign, class, exponent and coefficient or payload.
type Number = (bool, Kind, i64, Bits256);

/// Parameters of one width as IEEE 754 lists them.
#[derive(Clone, Copy)]
struct Format {
    /// Storage bits.
    k: usize,
    /// Bits of the coefficient or payload below the combination field and
    /// the exponent continuation.
    t: usize,
    /// Precision in digits.
    p: usize,
    /// Smallest quantum exponent.
    least: i64,
}

const F32: Format = Format {
    k: 32,
    t: 20,
    p: 7,
    least: -101,
};
const F64: Format = Format {
    k: 64,
    t: 50,
    p: 16,
    least: -398,
};
const F96: Format = Format {
    k: 96,
    t: 80,
    p: 25,
    least: -1559,
};
const F128: Format = Format {
    k: 128,
    t: 110,
    p: 34,
    least: -6176,
};
const F256: Format = Format {
    k: 256,
    t: 230,
    p: 70,
    least: -1_572_932,
};

fn small(x: u64) -> Bits256 {
    Bits256::from(x)
}

/// Power of ten.
fn ten(n: usize) -> Bits256 {
    small(10).pow(Bits256::from(n))
}

/// Decode a declet from its selector bits. Letters denote bits p through y
/// in the standard, most significant first.
fn digits(word: u64) -> u64 {
    let (pqr, stu, vwx, y) = (word >> 7, (word >> 4) & 7, (word >> 1) & 7, word & 1);
    let (r, u) = (pqr & 1, stu & 1);
    let (a, b, c) = match (vwx, stu >> 1) {
        (0..=3, _) => (pqr, stu, word & 7),
        (4, _) => (pqr, stu, 8 + y),
        (5, _) => (pqr, 8 + u, (stu & 6) + y),
        (6, _) => (8 + r, stu, (pqr & 6) + y),
        (_, 0) => (8 + r, 8 + u, (pqr & 6) + y),
        (_, 1) => (8 + r, (pqr & 6) + u, 8 + y),
        (_, 2) => (pqr, 8 + u, 8 + y),
        _ => (8 + r, 8 + u, 8 + y),
    };
    100 * a + 10 * b + c
}

/// The smallest word for each three digits is the canonical one.
fn canonical_declets() -> [u64; 1000] {
    let mut t = [0; 1000];
    for word in (0..1024).rev() {
        *t.get_mut(digits(word) as usize).unwrap() = word;
    }
    t
}

impl Format {
    /// Read any word.
    fn read(self, bits: Bits256, dpd: bool) -> Number {
        let bit = |n: usize| bits.bit(n);
        let get = |at: usize, n: usize| (bits >> at) & ((small(1) << n) - small(1));
        let word = |at: usize, n: usize| get(at, n).to::<u64>();
        let (k, t, p) = (self.k, self.t, self.p);
        let neg = bit(k - 1);
        let declets = || {
            let group = |i| small(digits(word(10 * i, 10))) * ten(3 * i);
            (0..t / 10).map(group).fold(Bits256::ZERO, |a, b| a + b)
        };
        let valid = |m: Bits256, p| if m < ten(p) { m } else { Bits256::ZERO };
        if word(k - 5, 4) == 15 {
            let payload = if !bit(k - 6) {
                return (neg, Kind::Infinite, 0, Bits256::ZERO);
            } else if dpd {
                declets()
            } else {
                valid(get(0, t), p - 1)
            };
            let kind = if bit(k - 7) {
                Kind::Signaling
            } else {
                Kind::Quiet
            };
            return (neg, kind, 0, payload);
        }
        let steering = word(k - 3, 2) == 3;
        // Bits of the exponent below its two leading bits.
        let tail = k - 6 - t;
        let (exp, coeff) = if dpd {
            let (top, lead) = if steering {
                (word(k - 5, 2), 8 + word(k - 6, 1))
            } else {
                (word(k - 3, 2), word(k - 6, 3))
            };
            (
                (top << tail) + word(t, tail),
                small(lead) * ten(p - 1) + declets(),
            )
        } else if steering {
            let m = (small(8) << t) + get(0, t + 1);
            (word(t + 1, tail + 2), valid(m, p))
        } else {
            (word(t + 3, tail + 2), valid(get(0, t + 3), p))
        };
        (neg, Kind::Finite, exp as i64 + self.least, coeff)
    }

    /// Write the canonical word of a number that fits the format.
    fn write(self, (neg, kind, exp, m): Number, dpd: bool, table: &[u64; 1000]) -> Bits256 {
        let (k, t, p) = (self.k, self.t, self.p);
        let tail = k - 6 - t;
        let sign = small(neg.into()) << (k - 1);
        let mut low = m;
        if dpd {
            low = Bits256::ZERO;
            for i in 0..t / 10 {
                let n = (m / ten(3 * i) % small(1000)).to::<usize>();
                low += small(*table.get(n).unwrap()) << (10 * i);
            }
        }
        sign + match kind {
            Kind::Infinite => small(30) << (k - 6),
            Kind::Quiet => (small(62) << (k - 7)) + low,
            Kind::Signaling => (small(63) << (k - 7)) + low,
            Kind::Finite => {
                let e = (exp - self.least) as u64;
                let lead = (m / ten(p - 1)).to::<u64>();
                if dpd {
                    let (top, rest) = (e >> tail, e % (1 << tail));
                    let comb = if lead < 8 {
                        8 * top + lead
                    } else {
                        24 + 2 * top + lead - 8
                    };
                    (small(comb) << (k - 6)) + (small(rest) << t) + low
                } else if m < small(8) << t {
                    (small(e) << (t + 3)) + m
                } else {
                    (small(3) << (k - 3)) + (small(e) << (t + 1)) + m - (small(8) << t)
                }
            }
        }
    }
}

fn mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let x = (*state ^ (*state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Raw 256-bit integer as a storage word.
macro_rules! raw {
    (Bits96, $x:expr) => {
        Bits96::try_from($x.to::<u128>()).unwrap()
    };
    (Bits256, $x:expr) => {
        $x
    };
    ($word:ident, $x:expr) => {
        $x.to::<$word>()
    };
}
/// Storage word as a 256-bit integer.
macro_rules! wide {
    (Bits96, $x:expr) => {
        Bits256::from($x.to_u128())
    };
    ($word:ident, $x:expr) => {
        Bits256::from($x)
    };
}

/// Check every operation that packs or unpacks a word of one type.
macro_rules! check {
    ($t:ident, $other:ident, $word:ident, $layout:ident, $n:literal, $dpd:literal, $f:ident) => {{
        type Layout = kernel::$layout;
        let table = canonical_declets();
        let mut state = $f.k as u64;
        let limit = ten($f.p);
        // The largest coefficients and payloads, and those just above.
        let near = [limit, limit / small(10)].map(|x| [x - small(1), x, x + small(1)]);
        let near = near.as_flattened();
        // Without optimization, spread the samples over the exponents.
        let (samples, step) = if cfg!(debug_assertions) {
            (15, 5)
        } else {
            (200, 1)
        };
        let mask = (small(1) << ($f.k - 12)) - small(1);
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
                        Bits256::from_limbs(limbs) >> (i % 4 * $f.k / 4)
                    }
                };
                let bits = (small(lead) << ($f.k - 12)) + (low & mask);
                let want = $f.read(bits, $dpd);
                let x = $t::from_bits(raw!($word, bits));
                let y = Fields::from(x.fields());
                assert_eq!((y.neg, y.kind, y.exp, y.coeff), want, "{bits:x}");

                let same = $f.write(want, $dpd, &table);
                let [bid, dpd] = [false, true].map(|dpd| $f.write(want, dpd, &table));
                assert_eq!(wide!($word, x.canonical().to_bits()), same, "{bits:x}");
                assert_eq!(x.is_canonical(), bits == same, "{bits:x}");
                assert_eq!(wide!($word, x.to_bid_bits()), bid, "{bits:x}");
                assert_eq!(wide!($word, x.to_dpd_bits()), dpd, "{bits:x}");
                let z = $other::from(x);
                assert_eq!(wide!($word, z.to_bid_bits()), bid, "{bits:x}");
                assert_eq!(wide!($word, $t::from(z).to_bits()), same, "{bits:x}");
                let [bid, dpd] =
                    [false, true].map(|dpd| $f.write($f.read(bits, dpd), $dpd, &table));
                let word = raw!($word, bits);
                assert_eq!(
                    wide!($word, $t::from_bid_bits(word).to_bits()),
                    bid,
                    "{bits:x}"
                );
                assert_eq!(
                    wide!($word, $t::from_dpd_bits(word).to_bits()),
                    dpd,
                    "{bits:x}"
                );

                // Finite numbers must pass through the entries of the kernel.
                let all = bits.into_limbs();
                let limbs: [u64; $n] = *all.first_chunk().unwrap();
                match decode::<Layout, $n>((limbs, $dpd)) {
                    Some(x) => {
                        let m = Bits256::from_limbs_slice(&x.coeff);
                        let z = (x.neg, Kind::Finite, x.exp + $f.least, m);
                        assert_eq!(z, want, "{bits:x}");
                        let again = encode::<Layout, $n>(x, $dpd);
                        assert_eq!(Bits256::from_limbs_slice(&again), same, "{bits:x}");
                    }
                    None => assert_ne!(y.kind, Kind::Finite, "{bits:x}"),
                }
            }
        }
    }};
}

macro_rules! widths {
    ($($name:ident: $bid:ident $dpd:ident $word:ident $layout:ident $n:literal $f:ident;)+) => {$(
        #[test]
        fn $name() {
            check!($bid, $dpd, $word, $layout, $n, false, $f);
            check!($dpd, $bid, $word, $layout, $n, true, $f);
        }
    )+};
}
widths! {
    words32: Bid32 Dpd32 u32 K32 1 F32;
    words64: Bid64 Dpd64 u64 K64 1 F64;
    words96: Bid96 Dpd96 Bits96 K96 2 F96;
    words128: Bid128 Dpd128 u128 K128 2 F128;
    words256: Bid256 Dpd256 Bits256 K256 4 F256;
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
        let ten = ten(k);
        values.extend([ten - small(1), ten, ten + small(1), Fields::MAX / ten]);
        values.push(Fields::MAX / small(7) / ten);
    }
    for m in values {
        for kind in [Kind::Finite, Kind::Quiet] {
            let (mut rest, lead) = (m, m / ten(69));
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
