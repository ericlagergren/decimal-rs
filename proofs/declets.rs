//! Exhaustive checks of the two production DPD tables. Compile with rustc
//! so array bounds and integer overflow are checked during const evaluation.

#[path = "../crates/numkit/src/dpd/encoding.rs"]
mod encoding;

use encoding::{DECODE, ENCODE};

/// Decode from the selector bits, independently of the encoder's case split
/// on the high bit of each input digit. Letters denote bits p through y
/// in the ten-bit DPD layout, most significant first.
const fn digits(word: u16) -> u16 {
    let pqr = word >> 7;
    let stu = (word >> 4) & 7;
    let vwx = (word >> 1) & 7;
    let (r, u, y) = (pqr & 1, stu & 1, word & 1);
    let (a, b, c) = match vwx {
        0..=3 => (pqr, stu, word & 7),
        4 => (pqr, stu, 8 + y),
        5 => (pqr, 8 + u, (stu & 6) + y),
        6 => (8 + r, stu, (pqr & 6) + y),
        _ => match stu >> 1 {
            0 => (8 + r, 8 + u, (pqr & 6) + y),
            1 => (8 + r, (pqr & 6) + u, 8 + y),
            2 => (pqr, 8 + u, 8 + y),
            _ => (8 + r, 8 + u, 8 + y),
        },
    };
    100 * a + 10 * b + c
}

const _: () = {
    let mut n = 0;
    while n < 1000 {
        let word = ENCODE[n];
        assert!(word < 1024);
        assert!(digits(word) as usize == n);
        n += 1;
    }
    let mut word = 0;
    while word < 1024 {
        let n = digits(word);
        assert!(n < 1000);
        assert!(DECODE[word as usize] == n);
        // The two most significant bits are redundant iff all digits
        // are 8 or 9. Canonicalization clears precisely these bits.
        let all_large = n / 100 >= 8 && n / 10 % 10 >= 8 && n % 10 >= 8;
        let canonical = if all_large { word & 255 } else { word };
        assert!(ENCODE[n as usize] == canonical);
        word += 1;
    }
};
