use std::format;

use super::{
    Decoded, Value, Wide, display, finite, fmt, scientific_finite, streamed, streamed_exponential,
};

/// Which notation to use.
#[derive(Clone, Copy)]
enum Style {
    Fixed,
    General,
    Exponential,
}

/// Render in one write, or in the general way for reference.
struct Text(Value, Style, bool);
impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let &Self(x, style, reference) = self;
        match (style, reference) {
            (Style::Fixed, false) => finite(x, f, true),
            (Style::General, false) => finite(x, f, false),
            (Style::Exponential, false) => scientific_finite(x, f, 'e'),
            (Style::Fixed, true) => streamed(x, f, true),
            (Style::General, true) => streamed(x, f, false),
            (Style::Exponential, true) => streamed_exponential(x, f, 'e'),
        }
    }
}

/// Compare every option that changes the text.
fn check(m: Wide, e: i64) {
    let n = format!("{m}").len();
    for neg in [false, true] {
        let v = Value::new(neg, m, e);
        for style in [Style::Fixed, Style::General, Style::Exponential] {
            // These would stream every zero.
            let long = e.abs() > 100;
            if long && matches!(style, Style::Fixed) {
                continue;
            }
            let (x, y) = (Text(v, style, false), Text(v, style, true));
            assert_eq!(format!("{x}"), format!("{y}"), "{m}e{e}");
            assert_eq!(format!("{x:+}"), format!("{y:+}"), "{m}e{e}");
            assert_eq!(format!("{x:*^90}"), format!("{y:*^90}"), "{m}e{e}");
            if long && matches!(style, Style::General) {
                continue;
            }
            let places = usize::try_from(-e).unwrap_or(0).min(200);
            let last = places.saturating_sub(1);
            for p in [0, 1, 2, 7, last, places, places + 3, n - 1, n, 45, 140] {
                assert_eq!(format!("{x:.p$}"), format!("{y:.p$}"), "{m}e{e} {p}");
                assert_eq!(
                    format!("{x:<+30.p$}"),
                    format!("{y:<+30.p$}"),
                    "{m}e{e} {p}"
                );
                assert_eq!(format!("{x:040.p$}"), format!("{y:040.p$}"), "{m}e{e} {p}");
            }
        }
    }
}

/// Compare the digits with ruint, and the text with the general code.
#[test]
fn text_matches_streamed_text() {
    let mut values = std::vec![(Wide::ONE << 128) - Wide::ONE, Wide::ONE << 128];
    values.extend([(Wide::ONE << 256) - Wide::ONE, Wide::ONE << 256]);
    let step = if cfg!(debug_assertions) { 7 } else { 1 };
    for k in (0..78).step_by(step) {
        let ten = Wide::from(10).pow(Wide::from(k));
        let sevens = ten / Wide::from(3) * Wide::from(7);
        // Half of a unit, with an even and an odd digit before it.
        let ties = [ten * Wide::from(25) / Wide::from(10), ten + (ten >> 1)];
        values.extend([ten - Wide::ONE, ten, ten + Wide::ONE, sevens]);
        values.extend(ties);
    }
    for m in values {
        let digits = format!("{m}");
        if digits.len() > 78 {
            continue;
        }
        let x = Text(Value::new(false, m, 0), Style::Fixed, false);
        assert_eq!(format!("{x}"), digits);
        for e in (-90..=30).step_by(step) {
            check(m, e);
        }
        for e in [-1_572_932, -6176, 6111, 1_572_795] {
            check(m, e);
        }
    }
}

/// Native coefficients enter the same code by another way.
#[test]
fn native_text_matches_streamed_text() {
    struct Shown(Decoded, bool);
    impl fmt::Display for Shown {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            display(self.0, f, self.1)
        }
    }
    for k in 0..39 {
        for m in [10u128.pow(k), 10u128.pow(k) - 1, u128::MAX - u128::from(k)] {
            for e in -60..=60 {
                let x = Decoded::finite(k % 2 == 0, m, e);
                let (a, b) = (Shown(x, false), Text(x.wide(), Style::General, true));
                assert_eq!(format!("{a}|{a:.2}"), format!("{b}|{b:.2}"));
                let (a, b) = (Shown(x, true), Text(x.wide(), Style::Fixed, true));
                assert_eq!(format!("{a}|{a:.2}"), format!("{b}|{b:.2}"));
            }
        }
    }
}
