//! Vector instructions for x86-64, the only module with unsafe code.
//!
//! Each kernel has a safe `const fn` with the same results elsewhere in the
//! crate, which serves constant expressions, other targets and older CPUs. A
//! kernel returns None if the CPU lacks an instruction or if the input needs
//! that general code, so callers never have to check either condition.
#![expect(
    unsafe_code,
    reason = "a masked load and calls that depend on the features of the CPU"
)]

use core::arch::x86_64::{
    __m256i, _mm256_extract_epi64, _mm256_madd_epi16, _mm256_maddubs_epi16,
    _mm256_mask_cmpeq_epi8_mask, _mm256_mask_cmplt_epu8_mask, _mm256_mask_test_epi8_mask,
    _mm256_maskz_compress_epi8, _mm256_maskz_expand_epi8, _mm256_maskz_loadu_epi8,
    _mm256_packus_epi32, _mm256_set1_epi8, _mm256_set1_epi16, _mm256_set1_epi32, _mm256_xor_si256,
};

use crate::literal::parse::{load, sign, sixteen};

/// Whether the build enables every feature of [`read`], which makes detection
/// unnecessary.
const COMPILED: bool = cfg!(all(
    target_feature = "avx2",
    target_feature = "avx512bw",
    target_feature = "avx512vl",
    target_feature = "avx512vbmi2",
    target_feature = "bmi1",
    target_feature = "lzcnt",
    target_feature = "popcnt"
));

/// Detection needs `std`.
#[cfg(not(any(feature = "std", test)))]
const fn detected() -> bool {
    false
}

/// Ask the CPU once and keep the combined answer. Every separate test of a
/// feature would add a load and a branch to each call.
#[cfg(any(feature = "std", test))]
#[inline]
fn detected() -> bool {
    use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

    /// Zero before the first call, then one for no and two for yes.
    static STATE: AtomicU8 = AtomicU8::new(0);

    #[cold]
    fn detect() -> bool {
        let found = std::is_x86_feature_detected!("avx2")
            && std::is_x86_feature_detected!("avx512bw")
            && std::is_x86_feature_detected!("avx512vl")
            && std::is_x86_feature_detected!("avx512vbmi2")
            && std::is_x86_feature_detected!("bmi1")
            && std::is_x86_feature_detected!("lzcnt")
            && std::is_x86_feature_detected!("popcnt");
        // Threads that race here store the same answer.
        STATE.store(1 + u8::from(found), Relaxed);
        found
    }

    match STATE.load(Relaxed) {
        0 => detect(),
        state => state == 2,
    }
}

/// Sign, coefficient and quantum of a finite number with at most 32 bytes
/// after the sign, like [`crate::literal::short`].
#[inline]
pub(crate) fn short(s: &str) -> Option<(bool, u128, i64)> {
    if !COMPILED && !detected() {
        return None;
    }
    let (neg, bytes) = sign(s.as_bytes());
    // SAFETY: the CPU has all features of the function.
    let (m, e) = unsafe { read(bytes) }?;
    Some((neg, m, e))
}

/// Load the text with one masked read, squeeze out the point and move the
/// digits to the end of the vector. No branch depends on the length, or on
/// the presence or position of the point.
#[target_feature(enable = "avx2,avx512bw,avx512vl,avx512vbmi2,bmi1,lzcnt,popcnt")]
fn read(bytes: &[u8]) -> Option<(u128, i64)> {
    if bytes.is_empty() || bytes.len() > 32 {
        return None;
    }
    // One bit for every byte of the mantissa.
    let mut live = u32::MAX >> (32 - bytes.len());
    // SAFETY: the mask selects only bytes of the slice. The instruction does
    // not access the others and suppresses faults for them.
    let text = unsafe { _mm256_maskz_loadu_epi8(live, bytes.as_ptr().cast()) };
    // Digits become their values and the point becomes 0x1e.
    let x = _mm256_xor_si256(text, _mm256_set1_epi8(0x30));
    let mut exp = 0;
    // Bit 6 is clear in digits and in the point, and set in letters.
    let letters = _mm256_mask_test_epi8_mask(live, x, _mm256_set1_epi8(0x40));
    if letters != 0 {
        let at = letters.trailing_zeros();
        let [b'e' | b'E', suffix @ ..] = bytes.get(at as usize..)? else {
            return None;
        };
        let (down, suffix) = sign(suffix);
        if suffix.is_empty() || suffix.len() > 9 {
            return None;
        }
        let n = sixteen(load(suffix))? as i64;
        exp = if down { -n } else { n };
        live = (1 << at) - 1;
    }
    let digits = _mm256_mask_cmplt_epu8_mask(live, x, _mm256_set1_epi8(10));
    let point = _mm256_mask_cmpeq_epi8_mask(live, x, _mm256_set1_epi8(0x1e));
    // Everything except the digits must be a single point.
    if digits == 0 || digits | point != live || point & point.wrapping_sub(1) != 0 {
        return None;
    }
    let packed = _mm256_maskz_compress_epi8(digits, x);
    let aligned = _mm256_maskz_expand_epi8(u32::MAX << digits.count_zeros(), packed);
    let places = if point == 0 {
        0
    } else {
        point.leading_zeros() as i64 - live.leading_zeros() as i64
    };
    let (high, low) = halves(aligned);
    Some((
        high as u128 * 10_000_000_000_000_000 + low as u128,
        exp - places,
    ))
}

/// Values of the first and of the last 16 digits. Combine neighbors into
/// two, four and then eight digits.
#[target_feature(enable = "avx2")]
fn halves(digits: __m256i) -> (u64, u64) {
    let two = _mm256_maddubs_epi16(digits, _mm256_set1_epi16(0x010a));
    let four = _mm256_madd_epi16(two, _mm256_set1_epi32(0x0001_0064));
    let four = _mm256_packus_epi32(four, four);
    let eight = _mm256_madd_epi16(four, _mm256_set1_epi32(0x0001_2710));
    let join = |x: u64| (x & 0xffff_ffff) * 100_000_000 + (x >> 32);
    (
        join(_mm256_extract_epi64::<0>(eight) as u64),
        join(_mm256_extract_epi64::<2>(eight) as u64),
    )
}

#[cfg(test)]
mod tests {
    use std::format;

    use super::{COMPILED, detected, short};
    use crate::literal;

    /// Replace each byte in turn at every length, with and without an
    /// exponent. This checks nothing on a CPU without the features.
    #[test]
    fn vectors_match_lanes() {
        if !COMPILED && !detected() {
            return;
        }
        let digits = "3141592653589793238462643383279502";
        for tail in ["", "e5", "E-123456789", "e+1234567890"] {
            for n in 0..=digits.len() {
                for point in 0..=n {
                    let (a, b) = digits[..n].split_at(point);
                    let dot = if b.is_empty() { "" } else { "." };
                    let text = format!("{a}{dot}{}{tail}", b.get(1..).unwrap_or(""));
                    let used = if b.is_empty() { n } else { n - 1 };
                    if used > 0 && text.len() <= 32 && tail.len() < 12 {
                        assert!(short(&text).is_some(), "{text}");
                    }
                    for i in 0..text.len() {
                        for b in 0..=0x7fu8 {
                            if tail.is_empty() || b"09+-./:eEu \0".contains(&b) {
                                let s =
                                    format!("{}{}{}", &text[..i], char::from(b), &text[i + 1..]);
                                if let Some(z) = short(&s) {
                                    assert_eq!(literal::short(&s), Some(z), "{s:?}");
                                }
                            }
                        }
                    }
                }
            }
        }
        for s in [
            "1\u{b0}2",
            "\u{ff10}",
            "-\u{80}.5",
            "1e\u{b1}",
            "",
            "-",
            "+.",
        ] {
            assert_eq!(short(s), None, "{s}");
        }
    }
}
