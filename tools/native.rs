//! Compare two decimal builds in one process, alternating their order.
use std::{hint::black_box, time::Instant};

const N: usize = 4096;

struct Stream(u64);
impl Stream {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
    fn value(&mut self, p: u32, case: &str) -> String {
        let (digits, e, neg) = match case {
            "short" => (1 + (self.next() % 3) as u32, -2, false),
            // Two 19-digit operands always require decimal128 rounding
            // but their 37- or 38-digit product fits in a u128.
            "compact" => (19, 0, false),
            "full67" | "full68" => (34, 0, false),
            "full" => (p, 0, false),
            _ => (
                1 + (self.next() % u64::from(p)) as u32,
                (self.next() % 19) as i32 - 9,
                self.next() & 1 != 0,
            ),
        };
        if digits > 38 {
            // A decimal256 coefficient can have 70 digits.
            let mut m = (1 + self.next() % 9).to_string();
            for _ in 1..digits {
                m.push(char::from(b'0' + (self.next() % 10) as u8));
            }
            return format!("{}{m}e{e}", if neg { "-" } else { "" });
        }
        let low = 10u128.pow(digits - 1);
        let random = (u128::from(self.next()) << 64) | u128::from(self.next());
        // A pair starting with 1 gives a 67-digit product, a pair
        // starting with 8 gives 68. Keep the original full mix too.
        let m = match case {
            "full67" => low + random % low,
            "full68" => 8 * low + random % low,
            _ => low + random % (9 * low),
        };
        format!("{}{m}e{e}", if neg { "-" } else { "" })
    }
}

#[inline(never)]
fn timed<T: Copy, R>(src: &[T], reps: usize, f: &impl Fn(T) -> R) -> u128 {
    let start = Instant::now();
    for _ in 0..reps {
        for &x in black_box(src) {
            black_box(f(black_box(x)));
        }
    }
    start.elapsed().as_nanos()
}

fn pair<T: Copy, R: Eq + std::fmt::Debug>(
    name: &str,
    src: &[T],
    a: impl Fn(T) -> R,
    b: impl Fn(T) -> R,
) {
    for &x in src {
        assert_eq!(a(x), b(x), "{name}");
    }
    let warm = timed(src, 3, &a).max(timed(src, 3, &b)).max(1);
    let reps = (6_000_000 / warm).clamp(4, 2048) as usize;
    for i in 0..24 {
        let (l, r) = if i % 2 == 0 {
            (timed(src, reps, &a), timed(src, reps, &b))
        } else {
            let z = timed(src, reps, &b);
            (timed(src, reps, &a), z)
        };
        println!("PAIR,{name},{i},{},{l},{r}", reps * src.len());
    }
}

// Measure short bursts of conversions after reading 4 MiB of unrelated
// memory. This adds cache pressure without asserting a particular miss rate.
// Only the decode burst and clock overhead contribute to the time.
fn pressure<T: Copy, R: Eq + std::fmt::Debug>(
    name: &str,
    src: &[T],
    a: impl Fn(T) -> R,
    b: impl Fn(T) -> R,
) {
    let buffer = vec![7u8; 4 * 1024 * 1024];
    let evict = || {
        let checksum = black_box(&buffer)
            .iter()
            .step_by(64)
            .fold(0usize, |v, &x| v + usize::from(x));
        black_box(checksum);
    };
    for &x in src {
        assert_eq!(a(x), b(x), "{name}");
    }
    for i in 0..24 {
        let (mut l, mut r) = (0, 0);
        for chunk in src.chunks_exact(128) {
            evict();
            if i % 2 == 0 {
                l += timed(chunk, 1, &a);
                evict();
                r += timed(chunk, 1, &b);
            } else {
                r += timed(chunk, 1, &b);
                evict();
                l += timed(chunk, 1, &a);
            }
        }
        println!("PAIR,{name},{i},{},{l},{r}", src.len());
    }
}

macro_rules! width {
    ($bid:ident,$dpd:ident,$p:literal,$bits:literal) => {{
        let cases: &[&str] = if $bits == 128 {
            &["short", "full", "mixed", "compact", "full67", "full68"]
        } else {
            &["short", "full", "mixed"]
        };
        for &case in cases {
            let mut rng = Stream(0x2f23000000001 + $bits);
            let mut bid = Vec::with_capacity(N);
            let mut dpd = Vec::with_capacity(N);
            for _ in 0..N {
                let x = rng.value($p, case).parse::<base::$bid>().unwrap();
                let y = rng.value($p, case).parse::<base::$bid>().unwrap();
                bid.push((x.to_bits(), y.to_bits()));
                dpd.push((x.to_dpd_bits(), y.to_dpd_bits()));
            }
            macro_rules! product {
                ($ty:ident,$src:ident) => {
                    pair(
                        &format!("{},{case},{},mul", $bits, stringify!($ty)),
                        &$src,
                        |(x, y)| (base::$ty::from_bits(x) * base::$ty::from_bits(y)).to_bits(),
                        |(x, y)| (trial::$ty::from_bits(x) * trial::$ty::from_bits(y)).to_bits(),
                    );
                };
            }
            product!($bid, bid);
            product!($dpd, dpd);
            let words: Vec<_> = dpd.iter().map(|x| x.0).collect();
            if case == "full" {
                pressure(
                    &format!("{},pressure,{},decode", $bits, stringify!($dpd)),
                    &words,
                    |x| base::$dpd::from_bits(x).to_bid_bits(),
                    |x| trial::$dpd::from_bits(x).to_bid_bits(),
                );
            }
            pair(
                &format!("{},{case},{},decode", $bits, stringify!($dpd)),
                &words,
                |x| base::$dpd::from_bits(x).to_bid_bits(),
                |x| trial::$dpd::from_bits(x).to_bid_bits(),
            );
        }
    }};
}

/// Use the same operands on both revisions. Compare raw encodings
/// before timing so signed zero and exponent changes are observable.
fn boundary_additions() {
    macro_rules! cases {
        ($ty:ident, $bits:literal) => {{
            type A = base::$ty;
            type B = trial::$ty;
            let tiny = A::MIN_POSITIVE_SUBNORMAL;
            for (case, x, y) in [
                ("subnormal", tiny, tiny),
                ("normal_edge", A::MIN_POSITIVE, tiny),
                ("overflow", A::MAX, A::MAX),
                ("ordinary", A::ONE, A::ONE),
            ] {
                let left = vec![(x, y); N];
                let right = vec![
                    (
                        B::from_le_bytes(x.to_le_bytes()),
                        B::from_le_bytes(y.to_le_bytes())
                    );
                    N
                ];
                fixed_pair(
                    &format!("{},{case},{},add", $bits, stringify!($ty)),
                    &left,
                    &right,
                    |&(a, b)| (a + b).to_le_bytes(),
                    |&(a, b)| (a + b).to_le_bytes(),
                );
            }
        }};
    }
    cases!(Bid64, 64);
    cases!(Bid128, 128);
    cases!(Dpd128, 128);
    cases!(Bid256, 256);
}

/// Exercise the shared division kernel, including a full dividend with
/// a one-word divisor. Decimal128 has a separate set of cases below.
fn division() {
    macro_rules! cases {
        ($ty:ident, $bits:literal) => {{
            type A = base::$ty;
            type B = trial::$ty;
            for case in [
                "full",
                "short",
                "mixed",
                "equal",
                "small_divisor",
                "reciprocal",
            ] {
                let mut rng = Stream(0xd17000 + $bits);
                let mut left = Vec::with_capacity(N);
                let mut right = Vec::with_capacity(N);
                for _ in 0..N {
                    let input = match case {
                        "short" | "mixed" => case,
                        _ => "full",
                    };
                    let mut next = || rng.value(A::DIGITS as u32, input).parse::<A>().unwrap();
                    let (x, y) = match case {
                        "equal" => {
                            let x = next();
                            (x, x)
                        }
                        "small_divisor" => (next(), "37".parse().unwrap()),
                        "reciprocal" => (A::ONE, next()),
                        _ => (next(), next()),
                    };
                    left.push((x, y));
                    right.push((
                        B::from_le_bytes(x.to_le_bytes()),
                        B::from_le_bytes(y.to_le_bytes()),
                    ));
                }
                fixed_pair(
                    &format!("{},{case},{},div", $bits, stringify!($ty)),
                    &left,
                    &right,
                    |&(x, y)| (x / y).to_le_bytes(),
                    |&(x, y)| (x / y).to_le_bytes(),
                );
            }
        }};
    }
    cases!(Bid32, 32);
    cases!(Bid64, 64);
    cases!(Bid96, 96);
    cases!(Bid256, 256);
}

/// Keep the full 34-digit case separate from exact quotients, mixed
/// widths and short controls. The two scale choices are timed separately.
fn division128() {
    for case in [
        "full",
        "below",
        "above",
        "equal",
        "neighbors",
        "seed_edges",
        "special",
        "tiny",
        "mixed",
        "short",
    ] {
        let mut rng = Stream(0xd17128);
        let mut bid = Vec::with_capacity(N);
        let mut dpd = Vec::with_capacity(N);
        for _ in 0..N {
            let input = match case {
                "short" | "mixed" => case,
                _ => "full",
            };
            let mut next = || rng.value(34, input).parse::<base::Bid128>().unwrap();
            let (mut x, mut y) = (next(), next());
            match case {
                "below" if x > y => std::mem::swap(&mut x, &mut y),
                "above" if x < y => std::mem::swap(&mut x, &mut y),
                "equal" => y = x,
                "special" => {
                    let (a, b) = match rng.next() % 6 {
                        0 => ("-0e-6176", "1e1"),
                        1 => ("NaN17", "-sNaN29"),
                        2 => ("-1", "0"),
                        3 => ("1", "-Infinity"),
                        4 => ("-Infinity", "Infinity"),
                        _ => ("-0", "0"),
                    };
                    x = a.parse().unwrap();
                    y = b.parse().unwrap();
                }
                "tiny" => {
                    // Force deferral below Etiny, including halfway cases.
                    x = format!("{}e-6176", 1 + rng.next() % 9).parse().unwrap();
                    y = if rng.next() & 1 == 0 { "2" } else { "11" }
                        .parse()
                        .unwrap();
                }
                "seed_edges" => {
                    // Cover both ends of the seed interval and the
                    // transitions across powers of two in the divisor.
                    let lo = 10u128.pow(33);
                    let hi = 10 * lo - 1;
                    let high = match rng.next() % 5 {
                        0 => (lo >> 80) + 1,
                        1 => hi >> 80,
                        k => 1 << (28 + k),
                    };
                    let d = (high << 80) + u128::from(rng.next() % 3) - 1;
                    let n = if rng.next() & 1 == 0 { lo } else { hi };
                    x = n.to_string().parse().unwrap();
                    y = d.to_string().parse().unwrap();
                }
                "neighbors" => {
                    // Adjacent coefficients straddling the scale choice.
                    // Place the divisor on either side of a seed boundary.
                    let high = 1_000_000_000 + rng.next() % 7_000_000_000;
                    let d = (u128::from(high) << 80) + u128::from(rng.next() % 3) - 1;
                    let n = if rng.next() & 1 == 0 { d - 1 } else { d + 1 };
                    x = n.to_string().parse().unwrap();
                    y = d.to_string().parse().unwrap();
                }
                _ => {}
            }
            bid.push((x.to_bits(), y.to_bits()));
            dpd.push((x.to_dpd_bits(), y.to_dpd_bits()));
        }
        macro_rules! compare {
            ($ty:ident, $src:ident) => {
                pair(
                    &format!("128,{case},{},div", stringify!($ty)),
                    &$src,
                    |(x, y)| (base::$ty::from_bits(x) / base::$ty::from_bits(y)).to_bits(),
                    |(x, y)| (trial::$ty::from_bits(x) / trial::$ty::from_bits(y)).to_bits(),
                );
            };
        }
        compare!(Bid128, bid);
        compare!(Dpd128, dpd);
    }
}

fn main() {
    runtime_arithmetic();
    const_products();
    numeric();
    scaled256();
    boundary_additions();
    division();
    division128();
    width!(Bid32, Dpd32, 7, 32);
    width!(Bid64, Dpd64, 16, 64);
    width!(Bid128, Dpd128, 34, 128);
    fused128();
}

/// Compare the usual 34-digit inputs at a common quantum, at unit
/// magnitude and across a carry. Cancellation removes 33 leading digits.
fn fused128() {
    for case in ["integer", "unit", "carry", "cancel", "distant", "short"] {
        let mut rng = Stream(0xf0a128);
        let mut bid = Vec::with_capacity(N);
        let mut dpd = Vec::with_capacity(N);
        let scale = match case {
            "integer" => 0,
            "carry" => 34,
            "distant" => 35,
            "short" => 2,
            _ => 33,
        };
        for _ in 0..N {
            let mut input = || {
                let leading = if case == "short" { 100 } else { 10u128.pow(33) };
                let random = (u128::from(rng.next()) << 64) | u128::from(rng.next());
                let n = if case == "carry" {
                    8 * leading + random % leading
                } else {
                    leading + random % (9 * leading)
                };
                format!("{n}e-{scale}").parse::<base::Bid128>().unwrap()
            };
            let x = input();
            let (y, z) = if case == "cancel" {
                ("1.000000000000000000000000000000001".parse().unwrap(), -x)
            } else {
                (input(), input())
            };
            bid.push((x.to_bits(), y.to_bits(), z.to_bits()));
            dpd.push((x.to_dpd_bits(), y.to_dpd_bits(), z.to_dpd_bits()));
        }
        macro_rules! compare {
            ($ty:ident, $src:ident) => {
                pair(
                    &format!("128,{case},{},fma", stringify!($ty)),
                    &$src,
                    |(x, y, z)| {
                        let word = base::$ty::from_bits;
                        word(x).mul_add(word(y), word(z)).to_bits()
                    },
                    |(x, y, z)| {
                        let word = trial::$ty::from_bits;
                        word(x).mul_add(word(y), word(z)).to_bits()
                    },
                );
            };
        }
        compare!(Bid128, bid);
        compare!(Dpd128, dpd);
    }
}

#[cfg(test)]
mod tests {
    use super::{N, Stream};

    /// The short benchmark must hit the exact path even on decimal32.
    #[test]
    fn short_inputs_multiply_without_rounding() {
        let mut rng = Stream(0x2f23000000001 + 32);
        for _ in 0..N {
            let x = rng.value(7, "short").parse::<trial::Bid32>().unwrap();
            let y = rng.value(7, "short").parse::<trial::Bid32>().unwrap();
            assert_eq!(
                x.mul_round(y, trial::Rounding::HalfEven).1,
                trial::Status::EMPTY
            );
        }
    }

    #[test]
    fn compact_inputs_need_rounding_but_fit_u128() {
        let mut rng = Stream(0x2f23000000001 + 128);
        let mut coeff = || {
            let s = rng.value(34, "compact");
            s.strip_suffix("e0").unwrap().parse::<u128>().unwrap()
        };
        for _ in 0..N {
            let m = coeff().checked_mul(coeff()).unwrap();
            assert!((37..=38).contains(&(m.ilog10() + 1)));
        }
    }

    #[test]
    fn full_products_take_the_intended_cut() {
        for (case, leading) in [("full67", 1), ("full68", 8)] {
            let mut rng = Stream(0x2f23000000001 + 128);
            for _ in 0..N {
                let s = rng.value(34, case);
                let n = s.strip_suffix("e0").unwrap().parse::<u128>().unwrap();
                assert_eq!(n / 10u128.pow(33), leading);
            }
        }
    }

    /// Full coefficients have exactly p decimal digits at quantum zero.
    #[test]
    fn full_inputs_keep_their_width() {
        for p in [7, 16, 25, 34, 70] {
            let mut rng = Stream(1);
            for _ in 0..N {
                let s = rng.value(p, "full");
                let n = s.strip_suffix("e0").unwrap();
                assert_eq!(n.len(), p as usize);
                assert!(!n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit()));
            }
        }
    }
}

/// Time prebuilt operands. Each revision reads its own native array stride.
fn fixed_pair<A, B, R: Eq + std::fmt::Debug>(
    name: &str,
    left: &[A],
    right: &[B],
    a: impl Fn(&A) -> R,
    b: impl Fn(&B) -> R,
) {
    fn measure<T, R>(src: &[T], reps: usize, f: &impl Fn(&T) -> R) -> u128 {
        let start = Instant::now();
        for _ in 0..reps {
            for x in black_box(src) {
                black_box(f(x));
            }
        }
        start.elapsed().as_nanos()
    }
    assert_eq!(left.len(), right.len());
    for (x, y) in left.iter().zip(right) {
        assert_eq!(a(x), b(y), "{name}");
    }
    let l = |n| measure(left, n, &a);
    let r = |n| measure(right, n, &b);
    let reps = (6_000_000 / l(3).max(r(3)).max(1)).clamp(4, 2048) as usize;
    for i in 0..24 {
        let (x, y) = if i % 2 == 0 {
            (l(reps), r(reps))
        } else {
            let y = r(reps);
            (l(reps), y)
        };
        println!("PAIR,{name},{i},{},{x},{y}", reps * left.len());
    }
}

fn scaled256() {
    let mut rng = Stream(0x256);
    let mut left = Vec::new();
    let mut right = Vec::new();
    for _ in 0..N * 16 {
        let words = [rng.next(), rng.next(), rng.next(), rng.next()];
        let scale = (rng.next() % 20) as i32;
        left.push(base::Scaled256::new(words, scale));
        right.push(trial::Scaled256::new(words, scale));
    }
    // Full coefficients normally require rounding, even when their scales fit.
    let pairs = |i: usize| (i, N - 1 - i);
    let l: Vec<_> = (0..N).map(pairs).map(|(i, j)| (left[i], left[j])).collect();
    let r: Vec<_> = (0..N)
        .map(pairs)
        .map(|(i, j)| (right[i], right[j]))
        .collect();
    fixed_pair(
        "256,full,Scaled256,round_mul",
        &l,
        &r,
        |&(x, y)| {
            let z = x.checked_mul(y, base::Rounding::HalfEven).unwrap();
            (z.raw(), z.scale())
        },
        |&(x, y)| {
            let z = x.checked_mul(y, trial::Rounding::HalfEven).unwrap();
            (z.raw(), z.scale())
        },
    );
    fixed_pair(
        "256,full,Scaled256,cmp",
        &l,
        &r,
        |(x, y)| x.cmp(y),
        |(x, y)| x.cmp(y),
    );
    fixed_pair(
        "256,full,Scaled256,read",
        &left,
        &right,
        |x| (x.raw(), x.scale()),
        |x| (x.raw(), x.scale()),
    );
    fixed_pair(
        "256,full,Scaled256,neg",
        &left,
        &right,
        |x| x.checked_neg().ok().map(|y| (y.raw(), y.scale())),
        |x| x.checked_neg().ok().map(|y| (y.raw(), y.scale())),
    );
    fixed_pair(
        "256,full,Scaled256,checked_add",
        &left[..N],
        &right[..N],
        |x| {
            x.checked_add(base::Scaled256::from_i128(17, 2))
                .ok()
                .map(|y| (y.raw(), y.scale()))
        },
        |x| {
            x.checked_add(trial::Scaled256::from_i128(17, 2))
                .ok()
                .map(|y| (y.raw(), y.scale()))
        },
    );
}

/// Small prices times rates at scale 2, and fractions using the whole
/// coefficient. For full precision |x| < 0.4 and 0.5 <= |y| < 1, so
/// x*y+x and x/y both fit. Parsing and result validation are untimed.
fn numeric() {
    macro_rules! measure {
        ($p:literal, $s:literal, $case:literal) => {{
            type A = base::Numeric<$p, $s>;
            type B = trial::Numeric<$p, $s>;
            let mut rng = Stream(0xdec1);
            let mut left = Vec::new();
            let mut right = Vec::new();
            for _ in 0..N {
                let mut value = |min, range, digits| {
                    let sign = if rng.next() & 1 == 0 { "" } else { "-" };
                    let first = min + rng.next() % range;
                    let mut s = format!("{sign}{first}");
                    for _ in 1..digits {
                        s.push(char::from(b'0' + (rng.next() % 10) as u8));
                    }
                    s.push_str(&format!("e-{}", $s));
                    s
                };
                let (x, y) = if $s == 2 {
                    (value(1u64, 9u64, 6), value(1, 9, 3))
                } else {
                    (value(1u64, 3u64, $p), value(5, 5, $p))
                };
                left.push((x.parse::<A>().unwrap(), y.parse::<A>().unwrap()));
                right.push((x.parse::<B>().unwrap(), y.parse::<B>().unwrap()));
            }
            let label = concat!($p, ",", $case, ",Numeric", $p, ",");
            fixed_pair(
                &format!("{label}cmp"),
                &left,
                &right,
                |(x, y)| x.cmp(y),
                |(x, y)| x.cmp(y),
            );
            fixed_pair(
                &format!("{label}checked_mul"),
                &left,
                &right,
                |&(x, y)| x.checked_mul(y, base::Rounding::HalfEven).unwrap().raw(),
                |&(x, y)| x.checked_mul(y, trial::Rounding::HalfEven).unwrap().raw(),
            );
            fixed_pair(
                &format!("{label}checked_div"),
                &left,
                &right,
                |&(x, y)| x.checked_div(y, base::Rounding::HalfEven).unwrap().raw(),
                |&(x, y)| x.checked_div(y, trial::Rounding::HalfEven).unwrap().raw(),
            );
            fixed_pair(
                &format!("{label}checked_mul_add"),
                &left,
                &right,
                |&(x, y)| {
                    x.checked_mul_add(y, x, base::Rounding::HalfEven)
                        .unwrap()
                        .raw()
                },
                |&(x, y)| {
                    x.checked_mul_add(y, x, trial::Rounding::HalfEven)
                        .unwrap()
                        .raw()
                },
            );
            fixed_pair(
                &format!("{label}checked_rem"),
                &left,
                &right,
                |&(x, y)| x.checked_rem(y).unwrap().raw(),
                |&(x, y)| x.checked_rem(y).unwrap().raw(),
            );
        }};
    }
    measure!(9, 2, "price");
    measure!(18, 2, "price");
    measure!(19, 2, "price");
    measure!(38, 2, "price");
    measure!(38, 38, "full");
    measure!(39, 2, "price");
    measure!(76, 76, "full");
}

/// Compare runtime use of the explicit const entry point with the existing
/// checked kernel. The same input pairs also exercise normal dispatch.
fn const_products() {
    macro_rules! bench {
        ($p:literal, $s:literal, $case:literal) => {{
            type A = base::Numeric<$p, $s>;
            type B = trial::Numeric<$p, $s>;
            let mut rng = Stream(0xfeed);
            let mut left = Vec::new();
            let mut right = Vec::new();
            for _ in 0..N {
                let mut value = || {
                    let sign = if rng.next() & 1 == 0 { "" } else { "-" };
                    let mut s = format!("{sign}1");
                    for _ in 1..$s {
                        s.push(char::from(b'0' + (rng.next() % 10) as u8));
                    }
                    s.push_str(&format!("e-{}", $s));
                    s
                };
                let (x, y) = (value(), value());
                left.push((x.parse::<A>().unwrap(), y.parse::<A>().unwrap()));
                right.push((x.parse::<B>().unwrap(), y.parse::<B>().unwrap()));
            }
            fixed_pair(
                concat!($p, ",", $case, ",Numeric", $p, ",const_mul_add"),
                &left,
                &right,
                |&(x, y)| {
                    x.checked_mul_add(y, x, base::Rounding::HalfEven)
                        .unwrap()
                        .raw()
                },
                |&(x, y)| {
                    x.const_mul_add(y, x, trial::Rounding::HalfEven)
                        .unwrap()
                        .raw()
                },
            );
            fixed_pair(
                concat!($p, ",", $case, ",Numeric", $p, ",const_mul"),
                &left,
                &right,
                |&(x, y)| x.checked_mul(y, base::Rounding::HalfEven).unwrap().raw(),
                |&(x, y)| x.const_mul(y, trial::Rounding::HalfEven).unwrap().raw(),
            );
        }};
    }
    bench!(19, 2, "compact");
    bench!(38, 38, "dense");
    bench!(76, 76, "dense");
}

/// Build both inputs outside the timed loop and check the stored scale
/// as well as the coefficient. All timed operations here are exact.
fn runtime_arithmetic() {
    macro_rules! cases {
        ($t:ident,$bits:literal) => {{
            for (case, scale) in [
                ("same", 2),
                ("mixed", 3),
                ("coarser", 0),
                ("gap8", 10),
                ("alternating", 0),
            ] {
                let mut rng = Stream(0x516a);
                let (mut left, mut right) = (Vec::with_capacity(N), Vec::with_capacity(N));
                for i in 0..N {
                    let (sx, scale) = if case == "alternating" {
                        (2 + (i / 2) % 2, 2 + i % 2)
                    } else {
                        (2, scale)
                    };
                    let x = format!("{}e-{sx}", (rng.next() % 2000001) as i64 - 1000000);
                    let y = format!("{}e-{scale}", (rng.next() % 20001) as i64 - 10000);
                    left.push((
                        x.parse::<base::$t>().unwrap(),
                        y.parse::<base::$t>().unwrap(),
                    ));
                    right.push((
                        x.parse::<trial::$t>().unwrap(),
                        y.parse::<trial::$t>().unwrap(),
                    ));
                }
                let label = format!("{},{case},{}", $bits, stringify!($t));
                macro_rules! sums {
                    ($op:ident) => {{
                        fixed_pair(
                            &format!("{label},{}", stringify!($op)),
                            &left,
                            &right,
                            |&(x, y)| {
                                let z = x.$op(y).unwrap();
                                (z.raw(), z.scale())
                            },
                            |&(x, y)| {
                                let z = x.$op(y).unwrap();
                                (z.raw(), z.scale())
                            },
                        );
                    }};
                }
                sums!(checked_add);
                sums!(checked_sub);
                if case == "alternating" {
                    continue;
                }
                fixed_pair(
                    &format!("{label},round_mul"),
                    &left,
                    &right,
                    |&(x, y)| {
                        let z = x.checked_mul(y, base::Rounding::HalfEven).unwrap();
                        (z.raw(), z.scale())
                    },
                    |&(x, y)| {
                        let z = x.checked_mul(y, trial::Rounding::HalfEven).unwrap();
                        (z.raw(), z.scale())
                    },
                );
                sums!(checked_mul_exact);
                fixed_pair(
                    &format!("{label},cmp"),
                    &left,
                    &right,
                    |(x, y)| x.cmp(y),
                    |(x, y)| x.cmp(y),
                );
            }
        }};
    }
    cases!(Compact64, 64);
    cases!(Scaled96, 96);
    cases!(Scaled128, 128);
    cases!(Scaled256, 256);
}
