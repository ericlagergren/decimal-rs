//! Encode and decode a declet (three digits in ten bits).
//!
//! The low bit of each digit has a fixed position. The other
//! seven bits depend on which digits are large (8 or 9).

/// Pack three decimal digits from 000 through 999 into a canonical declet.
const fn declet(n: u16) -> u16 {
    let (a, b, c) = (n / 100, n / 10 % 10, n % 10);
    let (x, y, z) = (a & 6, b & 6, c & 6);
    let flags = (a & 1) << 7 | (b & 1) << 4 | c & 1;
    // Each low bit is invariant. The locations of the high digit bits
    // depend only on which digits are 8 or 9.
    flags
        | match (a >= 8, b >= 8, c >= 8) {
            (false, false, false) => x << 7 | y << 4 | z,
            (false, false, true) => x << 7 | y << 4 | 8,
            (false, true, false) => x << 7 | z << 4 | 10,
            (false, true, true) => x << 7 | 78,
            (true, false, false) => z << 7 | y << 4 | 12,
            (true, false, true) => y << 7 | 46,
            (true, true, false) => z << 7 | 14,
            (true, true, true) => 110,
        }
}

/// Canonical declets indexed by three-digit integers.
#[expect(
    clippy::indexing_slicing,
    reason = "all table writes are checked at compile time"
)]
pub(crate) const ENCODE: [u16; 1000] = {
    let mut t = [0; 1000];
    let mut n = 0;
    while n < 1000 {
        t[n] = declet(n as u16);
        n += 1;
    }
    t
};

/// Only 1,000 of the 1,024 bit patterns are canonical.
/// For three large digits the top two bits are ignored. Fill
/// all four encodings so decoding is a single lookup.
#[expect(
    clippy::indexing_slicing,
    reason = "all table writes are checked at compile time"
)]
pub(crate) const DECODE: [u16; 1024] = {
    let mut t = [0; 1024];
    let mut n = 0;
    while n < 1000 {
        let v = ENCODE[n] as usize;
        t[v] = n as u16;
        if v & 0b110_1110 == 0b110_1110 {
            t[v | 256] = n as u16;
            t[v | 512] = n as u16;
            t[v | 768] = n as u16;
        }
        n += 1;
    }
    t
};
