/// Small powers fit natively. For the rest, each exponent prefix is
/// at most n, so overflow of a prefix rules out a 153-digit answer.
const fn exact_power(m: Wide, n: u32) -> Option<Wide> {
    use crate::bounded::{POWERS, greater};
    let bits = m.bit_len();
    if bits <= 128 {
        let [a, b, ..] = m.into_limbs();
        let x = a as u128 | ((b as u128) << 64);
        let z = if n == 2 {
            x.checked_mul(x)
        } else {
            x.checked_pow(n)
        };
        if let Some(z) = z {
            return Some(Decoded::finite(false, z, 0).wide().m);
        }
    }
    if n == 0 {
        return Some(Wide::ONE);
    }
    // m >= 2^(bits-1). Skip powers too large even at this lower bound.
    let limit = POWERS[153];
    if (bits.saturating_sub(1) as u64) * n as u64 >= limit.bit_len() as u64 {
        return None;
    }
    // ruint has a shift fast path for powers of two in a single limb.
    let z = if bits <= 64 && m.as_limbs()[0].is_power_of_two() {
        let Some(z) = m.checked_pow(Wide::from_limbs_slice(&[n as u64])) else {
            return None;
        };
        z
    } else {
        // Start with the leading one bit. No final unused square.
        let mut z = m;
        let mut bit = n.ilog2();
        while bit > 0 {
            bit -= 1;
            let Some(square) = z.checked_mul(z) else {
                return None;
            };
            z = square;
            if n >> bit & 1 != 0 {
                let Some(product) = z.checked_mul(m) else {
                    return None;
                };
                z = product;
            }
        }
        z
    };
    if greater(limit, z) { Some(z) } else { None }
}
