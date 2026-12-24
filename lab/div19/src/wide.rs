//! Larger algorithms, selected independently of the base case thresholds.
use crate::{DEFAULT, Error, Tuning, fast};

/// Algorithm cutoffs in decimal limbs. Set a cutoff to usize::MAX to disable it.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct Plan {
    /// Karatsuba and recursive division cutoffs.
    pub small: Tuning,
    /// Minimum equal factor size for Toom-3 (minimum 12).
    pub toom: usize,
    /// Minimum equal factor size for the integer transform.
    pub ntt: usize,
    /// Minimum divisor width for automatic reciprocal division.
    pub newton: usize,
}

impl Plan {
    /// Keep the earlier Karatsuba and recursive division algorithms alone.
    pub const fn base(small: Tuning) -> Self {
        Self {
            small,
            toom: usize::MAX,
            ntt: usize::MAX,
            newton: usize::MAX,
        }
    }
    /// Workspace for an equal-width product, in u64s. Saturates on overflow.
    pub const fn mul_space(self, n: usize) -> usize {
        if n >= self.toom || n >= self.ntt {
            n.saturating_mul(16)
        } else {
            fast::kar_space(n)
        }
    }
    /// Workspace for the significant dividend and divisor lengths, in u64s.
    pub const fn div_space(self, n: usize, m: usize) -> usize {
        if m < 2 || n <= m {
            return 0;
        }
        let w = if n - m < m { n - m } else { m };
        if m >= self.newton && n - m >= m {
            crate::reciprocal_scratch_len(m).saturating_add(m + 2)
        } else {
            fast::workspace(w, m, self)
        }
    }
}
/// Target-specific plan used by the workspace APIs.
pub const PLAN: Plan = Plan {
    small: DEFAULT,
    toom: if cfg!(target_arch = "aarch64") {
        160
    } else {
        320
    },
    ntt: 512,
    newton: usize::MAX,
};

/// Multiply n by n limbs into 2n limbs. Invalid lengths or digits return false
/// before writing. Insufficient scratch selects a smaller algorithm.
pub const fn mul_with_plan(a: &[u64], b: &[u64], out: &mut [u64], s: &mut [u64], p: Plan) -> bool {
    if a.len() != b.len() || out.len() != 2 * a.len() || !crate::valid(a) || !crate::valid(b) {
        return false;
    }
    product(out, a, b, s, p);
    true
}
/// Select algorithms explicitly. See [crate::div_rem_with_scratch].
///
/// # Errors
/// Returns the same input and buffer errors as [crate::div_rem].
pub const fn div_rem_with_plan(
    u: &mut [u64],
    v: &[u64],
    q: &mut [u64],
    s: &mut [u64],
    plan: Plan,
) -> Result<(usize, usize), Error> {
    crate::dispatch(u, v, q, s, plan, None)
}
pub(crate) const fn product(z: &mut [u64], a: &[u64], b: &[u64], s: &mut [u64], p: Plan) {
    let n = a.len();
    if n >= 2 && n >= p.ntt && n <= crate::ntt::LIMIT {
        let length = (2 * n).next_power_of_two();
        if s.len() >= 4 * n + 3 * length {
            crate::ntt::multiply(z, a, b, s, length);
            return;
        }
    }
    if n >= 12 && n >= p.toom && s.len() >= 8 * (n.div_ceil(3) + 1) {
        crate::toom::multiply(z, a, b, s, p);
    } else if s.len() >= fast::kar_space(n) {
        fast::kar(z, a, b, s, p.small.karatsuba);
    } else {
        fast::school(z, a, b);
    }
}
