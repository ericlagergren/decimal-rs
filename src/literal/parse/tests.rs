use std::format;

use super::{Kind, Wide, eight, grouped, lanes_of_digits, long, scan, short};

/// Every byte at every position, with digits everywhere else.
#[test]
fn eight_digits_accepts_only_digits() {
    assert_eq!(eight(*b"12345678"), Some(12_345_678));
    for fill in *b"09" {
        for i in 0..8 {
            for b in 0..=u8::MAX {
                let mut chunk = [fill; 8];
                *chunk.get_mut(i).unwrap() = b;
                let want = core::str::from_utf8(&chunk)
                    .ok()
                    .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
                    .and_then(|s| s.parse().ok());
                assert_eq!(eight(chunk), want, "{chunk:?}");
            }
        }
    }
}

/// The short scanner may decline text but never disagrees with the
/// general one. Cover word and chunk boundaries at every length.
#[test]
fn short_scan_matches_general_scan() {
    let digits = "9081726354445362718090817263544453627180";
    let mut accepted = 0;
    for sign in ["", "-", "+"] {
        for n in 0..=digits.len() {
            for point in 0..=n + 1 {
                for tail in [
                    "",
                    "e0",
                    "E+12",
                    "e-999999999",
                    "e1234567890",
                    "e",
                    "e+",
                    "e1x",
                    ".",
                    "x",
                ] {
                    let (a, b) = digits[..n].split_at(point.min(n));
                    let dot = if point > n { "" } else { "." };
                    let s = format!("{sign}{a}{dot}{b}{tail}");
                    let Some((neg, m, e)) = short(&s) else {
                        // Text within the documented limits must not fall back.
                        assert!(
                            n == 0 || n > 38 || scan(&s, true).is_err() || tail == "e1234567890"
                        );
                        continue;
                    };
                    accepted += 1;
                    let (kind, v) = scan(&s, true).unwrap();
                    assert_eq!(kind, Kind::Finite, "{s}");
                    assert_eq!(
                        (v.neg, v.m, v.e, v.tail),
                        (neg, Wide::from(m), e, false),
                        "{s}"
                    );
                }
            }
        }
    }
    assert!(accepted > 5_000);
}

#[test]
fn group_boundaries_and_sticky_tail() {
    let digits = "901234567800000000".repeat(6);
    for len in 38..=digits.len() {
        let input = &digits[..len];
        let (kept, discarded) = input.split_at(len.min(78));
        let expected = kept
            .bytes()
            .fold(Wide::ZERO, |n, b| n * Wide::from(10) + Wide::from(b - b'0'));
        for point in 0..=len {
            let (a, b) = input.split_at(point);
            let s = format!("-000{a}.{b}e+5");
            let (_, v) = scan(&s, true).unwrap();
            assert_eq!(v.m, expected, "{s}");
            assert_eq!(v.e, 5 - b.len() as i64 + discarded.len() as i64, "{s}");
            assert_eq!(v.tail, discarded.bytes().any(|c| c != b'0'), "{s}");
            assert!(v.neg);
            assert!(scan(&format!("{a}x{b}"), false).is_err());
        }
    }
    for suffix in ["00000000", "00000001", "10000000"] {
        let s = format!("1.{}{suffix}", "0".repeat(77));
        let (_, v) = scan(&s, true).unwrap();
        assert_eq!(v.e, -77);
        assert_eq!(v.tail, suffix != "00000000");
    }
}

/// The same for numbers of up to four groups of digits.
#[test]
fn long_scan_matches_general_scan() {
    let digits = "90817263544453627180".repeat(4);
    let nines = "9".repeat(80);
    let zeros = format!("{}1{}", "0".repeat(19), "0".repeat(60));
    for digits in [&digits, &nines, &zeros] {
        for n in 0..=digits.len() {
            for point in 0..=n + 1 {
                for tail in ["", "E+12", "e-999999999", "e1234567890", "e", "."] {
                    let (a, b) = digits[..n].split_at(point.min(n));
                    let dot = if point > n { "" } else { "." };
                    let s = format!("-{a}{dot}{b}{tail}");
                    let want = scan(&s, true);
                    let Some(v) = long(&s) else {
                        assert!(n == 0 || n > 76 || want.is_err() || tail == "e1234567890");
                        continue;
                    };
                    assert!(n <= 76);
                    let (kind, w) = want.unwrap();
                    assert_eq!(kind, Kind::Finite, "{s}");
                    assert_eq!((v.neg, v.m, v.e, v.tail), (w.neg, w.m, w.e, w.tail), "{s}");
                }
            }
        }
    }
}

/// Replace each byte in turn at every length that the lanes take and at
/// the first ones that they decline.
#[test]
fn lanes_match_groups() {
    let check = |s: &str| {
        let want = grouped(s);
        assert_eq!(short(s), want, "{s:?}");
        // The dispatch depends on the target, so call the lanes directly.
        if let Some((m, e)) = lanes_of_digits(s.as_bytes()) {
            assert_eq!(want, Some((false, m, e)), "{s:?}");
        }
    };
    let digits = "3141592653589793238462643383279502";
    for tail in ["", "e5", "E-123456789", "e+1234567890"] {
        for n in 0..=digits.len() {
            for point in 0..=n {
                // The point replaces a digit, so that n stays the length.
                let (a, b) = digits[..n].split_at(point);
                let dot = if b.is_empty() { "" } else { "." };
                let text = format!("{a}{dot}{}{tail}", b.get(1..).unwrap_or(""));
                check(&text);
                let used = if b.is_empty() { n } else { n - 1 };
                if used > 0 && n <= 32 && tail.len() < 12 {
                    assert!(lanes_of_digits(text.as_bytes()).is_some(), "{text}");
                }
                for i in 0..text.len() {
                    for b in 0..=0x7fu8 {
                        if tail.is_empty() || b"09+-./:eEu \0".contains(&b) {
                            check(&format!(
                                "{}{}{}",
                                &text[..i],
                                char::from(b),
                                &text[i + 1..]
                            ));
                        }
                    }
                }
            }
        }
    }
    // Bytes above the ASCII range never pass for digits.
    for s in [
        "1\u{b0}2",
        "\u{ff10}",
        "12345678901234\u{b1}",
        "-\u{80}.5",
        "1e\u{b1}",
    ] {
        assert_eq!(short(s), None, "{s}");
    }
}
