//! Paired BID and DPD timings with equal inputs and result-bit checks.

use std::{hint::black_box, time::Instant};

use decimal::{Bid32, Bid64, Bid128, DecimalRoots, Dpd32, Dpd64, Dpd128};

/// Double the batch size until timing overhead is small. Return the
/// iterations and elapsed nanoseconds of the last batch only.
fn sample<T>(f: impl Fn() -> T) -> (u64, u128) {
    let mut n = 128;
    loop {
        let start = Instant::now();
        for _ in 0..n {
            black_box(f());
        }
        let ns = start.elapsed().as_nanos();
        if ns >= 3_000_000 {
            return (n, ns);
        }
        n *= 2;
    }
}

/// Alternate execution order to distribute clock and load changes.
fn paired<B, D>(label: &str, bid: impl Fn() -> B, dpd: impl Fn() -> D) {
    for i in 0..16 {
        let ((bn, bt), (dn, dt)) = if i % 2 == 0 {
            (sample(&bid), sample(&dpd))
        } else {
            let d = sample(&dpd);
            (sample(&bid), d)
        };
        println!("{label},{i},{bn},{bt},{dn},{dt}");
    }
}

/// Time the same expression at each encoding. Decimal inputs are
/// parsed independently. The transcode and pack rows convert between formats.
macro_rules! width {
    ($bid:ty, $dpd:ty, $full:literal, $rhs:literal) => {{
        let bits = size_of::<$bid>() * 8;
        for (case, a, b) in [("short", "123.45", "2.50"), ("full", $full, $rhs)] {
            let (x, y) = (a.parse::<$bid>()?, b.parse::<$bid>()?);
            let (p, q) = (a.parse::<$dpd>()?, b.parse::<$dpd>()?);
            assert_eq!(x.to_bid_bits(), p.to_bid_bits());
            assert_eq!(y.to_bid_bits(), q.to_bid_bits());
            // Include the native decode and the opposite format's encode.
            let to_dpd = || black_box(x).to_dpd_bits();
            let to_bid = || black_box(p).to_bid_bits();
            assert_eq!(to_dpd(), p.to_bits());
            assert_eq!(to_bid(), x.to_bits());
            paired(&format!("{bits},{case},transcode"), to_dpd, to_bid);

            macro_rules! compare {
                ($op:literal, $left:expr, $right:expr) => {{
                    let label = format!("{bits},{case},{}", $op);
                    let bid = || $left;
                    let dpd = || $right;
                    assert_eq!(bid().to_bid_bits(), dpd().to_bid_bits(), "{label}");
                    paired(&label, bid, dpd);
                }};
            }
            compare!(
                "add",
                black_box(x) + black_box(y),
                black_box(p) + black_box(q)
            );
            compare!(
                "add_carry",
                black_box(x) + black_box(x),
                black_box(p) + black_box(p)
            );
            compare!(
                "sub_aligned",
                black_box(x) - black_box(<$bid>::ONE),
                black_box(p) - black_box(<$dpd>::ONE)
            );
            compare!(
                "mul",
                black_box(x) * black_box(y),
                black_box(p) * black_box(q)
            );
            // For full inputs these products have 2p and 2p-1 digits.
            compare!(
                "square_high",
                black_box(x) * black_box(x),
                black_box(p) * black_box(p)
            );
            compare!(
                "square_low",
                black_box(y) * black_box(y),
                black_box(q) * black_box(q)
            );
            compare!(
                "div",
                black_box(x) / black_box(y),
                black_box(p) / black_box(q)
            );
            if bits == 128 && case == "full" {
                // Last four-digit divisor and first normalized divisor.
                for (label, divisor) in [("div_4_digits", "9999"), ("div_5_digits", "10000")] {
                    let a = divisor.parse::<$bid>()?;
                    let b = divisor.parse::<$dpd>()?;
                    let bid = || black_box(x) / black_box(a);
                    let dpd = || black_box(p) / black_box(b);
                    assert_eq!(bid().to_bid_bits(), dpd().to_bid_bits());
                    paired(&format!("{bits},{case},{label}"), bid, dpd);
                }
            }
            let ten = "10".parse::<$bid>()?;
            let ten_dpd = "10".parse::<$dpd>()?;
            compare!(
                "div_exact",
                black_box(x) / black_box(ten),
                black_box(p) / black_box(ten_dpd)
            );
            compare!(
                "div_reciprocal",
                black_box(<$bid>::ONE) / black_box(x),
                black_box(<$dpd>::ONE) / black_box(p)
            );
            compare!(
                "rem",
                black_box(x) % black_box(y),
                black_box(p) % black_box(q)
            );
            compare!(
                "fma",
                black_box(x).mul_add(black_box(y), black_box(x)),
                black_box(p).mul_add(black_box(q), black_box(p))
            );
            compare!("sqrt", black_box(x).sqrt(), black_box(p).sqrt());
            let bid = || DecimalRoots::try_sqrt(&black_box(x));
            let dpd = || DecimalRoots::try_sqrt(&black_box(p));
            assert_eq!(bid()?.to_bid_bits(), dpd()?.to_bid_bits());
            paired(&format!("{bits},{case},generic_sqrt"), bid, dpd);
            let bid = || black_box(x).try_sin();
            let dpd = || black_box(p).try_sin();
            assert_eq!(bid()?.to_bid_bits(), dpd()?.to_bid_bits());
            paired(&format!("{bits},{case},sin"), bid, dpd);
            let bid = || black_box(x).try_cos();
            let dpd = || black_box(p).try_cos();
            assert_eq!(bid()?.to_bid_bits(), dpd()?.to_bid_bits());
            paired(&format!("{bits},{case},cos"), bid, dpd);
            let bid = || black_box(x).try_tan();
            let dpd = || black_box(p).try_tan();
            assert_eq!(bid()?.to_bid_bits(), dpd()?.to_bid_bits());
            paired(&format!("{bits},{case},tan"), bid, dpd);
            let bid = || black_box(x).try_sin_cos();
            let dpd = || black_box(p).try_sin_cos();
            let (s, c) = bid()?;
            let (u, v) = dpd()?;
            assert_eq!(s.to_bits(), u.to_bid_bits());
            assert_eq!(c.to_bits(), v.to_bid_bits());
            paired(&format!("{bits},{case},sin_cos"), bid, dpd);
        }

        for (case, s) in [("exact", $full), ("tail", concat!($full, "501"))] {
            let bid = || <$bid>::parse_round(black_box(s), decimal::Rounding::HalfEven);
            let dpd = || <$dpd>::parse_round(black_box(s), decimal::Rounding::HalfEven);
            let (b, bf) = bid()?;
            let (d, df) = dpd()?;
            assert_eq!((b.to_bits(), bf), (d.to_bid_bits(), df));
            paired(&format!("{bits},{case},parse_round"), bid, dpd);
            paired(
                &format!("{bits},{case},parse_exact"),
                || <$bid>::parse_exact(black_box(s)),
                || <$dpd>::parse_exact(black_box(s)),
            );
        }

        // Both inputs have at most three digits. Even decimal32
        // represents their product exactly with the input quantum sum.
        let (x, y) = ("-9.97".parse::<$bid>()?, "8.93".parse::<$bid>()?);
        let (p, q) = ("-9.97".parse::<$dpd>()?, "8.93".parse::<$dpd>()?);
        let bid = || black_box(x) * black_box(y);
        let dpd = || black_box(p) * black_box(q);
        assert_eq!(bid().to_bits(), dpd().to_bid_bits());
        paired(&format!("{bits},three_digit,mul_exact"), bid, dpd);

        // Use all nines to exercise a large leading digit and every
        // declet, including the split at 18 digits in decimal128.
        let all_nines = <$bid>::MAX_COEFFICIENT.to_string();
        let x = all_nines.parse::<$bid>()?;
        let p = all_nines.parse::<$dpd>()?;
        let bid = || black_box(x).to_dpd_bits();
        let dpd = || black_box(p).to_bid_bits();
        assert_eq!(bid(), p.to_bits());
        assert_eq!(dpd(), x.to_bits());
        paired(&format!("{bits},nines,pack"), bid, dpd);

        // Force noncanonical declets through the numeric decoder.
        // The BID column is the reverse conversion on the same value.
        let tail = (1 << (10 * (<$dpd>::DIGITS / 3))) - 1;
        let aliases = <$dpd>::from_bits(<$dpd>::ZERO.to_bits() | tail);
        let b = <$bid>::from_dpd_bits(aliases.to_bits());
        let bid = || black_box(b).to_dpd_bits();
        let dpd = || black_box(aliases).to_bid_bits();
        assert_eq!(bid(), aliases.canonical().to_bits());
        assert_eq!(dpd(), b.to_bits());
        paired(&format!("{bits},aliases,transcode"), bid, dpd);

        // DPD 0x3ff and 0x0ff both represent 999. Repair only the first.
        for (case, tail) in [("canonical", 0x0ff), ("redundant", 0x3ff)] {
            let d = <$dpd>::from_bits(<$dpd>::ZERO.to_bits() | tail);
            let b = <$bid>::from_dpd_bits(d.to_bits());
            let bid = || black_box(b).canonical();
            let dpd = || black_box(d).canonical();
            assert_eq!(dpd().to_bits(), bid().to_dpd_bits());
            paired(&format!("{bits},{case},canonicalize"), bid, dpd);
        }
    }};
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("bits,case,operation,round,bid_iterations,bid_ns,dpd_iterations,dpd_ns");
    let a = "123.45".parse::<Bid128>()?;
    let b = "6.79".parse::<Bid128>()?;
    let x = "123.45".parse::<Dpd128>()?;
    let y = "6.79".parse::<Dpd128>()?;
    paired(
        "128,const,div",
        || black_box(a).const_div(black_box(b)),
        || black_box(x).const_div(black_box(y)),
    );
    paired(
        "128,runtime,div",
        || black_box(a) / black_box(b),
        || black_box(x) / black_box(y),
    );
    paired(
        "128,const,fma",
        || black_box(a).const_mul_add(black_box(b), black_box(a)),
        || black_box(x).const_mul_add(black_box(y), black_box(x)),
    );
    paired(
        "128,runtime,fma",
        || black_box(a).mul_add(black_box(b), black_box(a)),
        || black_box(x).mul_add(black_box(y), black_box(x)),
    );
    for (case, value) in [
        ("near_half_pi", "1.570796326794897"),
        ("near_pi", "3.141592653589793"),
    ] {
        let x = value.parse::<Bid64>()?;
        let y = value.parse::<Dpd64>()?;
        let bid = || black_box(x).try_tan();
        let dpd = || black_box(y).try_tan();
        assert_eq!(bid()?.to_bits(), dpd()?.to_bid_bits());
        paired(&format!("64,{case},tan"), bid, dpd);
        let bid = || black_box(x).try_sin_cos();
        let dpd = || black_box(y).try_sin_cos();
        let (s, c) = bid()?;
        let (u, v) = dpd()?;
        assert_eq!(s.to_bits(), u.to_bid_bits());
        assert_eq!(c.to_bits(), v.to_bid_bits());
        paired(&format!("64,{case},sin_cos"), bid, dpd);
    }
    width!(Bid32, Dpd32, "9.876543", "1.234567");
    width!(Bid64, Dpd64, "9.876543210987654", "1.234567890123456");
    width!(
        Bid128,
        Dpd128,
        "9.876543210987654321098765432109876",
        "1.234567890123456789012345678901234"
    );
    let (x, y) = ("1.00".parse::<Bid128>()?, Bid128::ONE);
    let (p, q) = ("1.00".parse::<Dpd128>()?, Dpd128::ONE);
    let bid = || black_box(x).total_cmp(&black_box(y));
    let dpd = || black_box(p).total_cmp(&black_box(q));
    assert_eq!(bid(), dpd());
    paired("128,quantum,total_cmp", bid, dpd);
    let bid = || black_box(x).next_toward(black_box(Bid128::ZERO));
    let dpd = || black_box(p).next_toward(black_box(Dpd128::ZERO));
    assert_eq!(bid().to_bits(), dpd().to_bid_bits());
    paired("128,decade,next_toward", bid, dpd);
    Ok(())
}
