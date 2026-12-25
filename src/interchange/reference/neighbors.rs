//! The next numbers up, down and toward another number, compared with the
//! model bit by bit. Each result has to be canonical.

use std::{vec, vec::Vec};

use super::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Model, Number,
    Status, U256, Word, operands::random,
};
use crate::InterchangeContext;

/// Take every number in a release build and some without optimization.
const SAMPLE: usize = if cfg!(debug_assertions) { 11 } else { 1 };

impl<const B: usize, const L: usize> Model<B, L> {
    /// Coefficients of every length: a power of ten, the numbers beside it
    /// and random digits.
    fn lengths(&self) -> Vec<U256> {
        let one = U256::from(1);
        let digits = |(n, x)| {
            let ten = U256::from(self.ten(n));
            [ten, ten + one, ten * U256::from(10) - one, x % ten + ten]
        };
        (0..self.p).zip(random()).flat_map(digits).collect()
    }

    /// Exponents next to both limits and to the least normal number, and
    /// those where a coefficient of some length just gets P digits.
    fn exponents(&self) -> Vec<i64> {
        let (p, low, top) = (self.p, self.etiny(), self.etop());
        let mut all = vec![0, -p, self.emin(), top - p, top - 1, top];
        all.extend((-1..=p + 1).map(|d| low + d));
        all.retain(|e| (low..=top).contains(e));
        all
    }

    /// Finite numbers with every pair of these.
    fn finite(&self) -> impl Iterator<Item = Number> {
        let (coeffs, exps) = (self.lengths(), self.exponents());
        let n = coeffs.len();
        (0..n * exps.len()).step_by(SAMPLE).flat_map(move |i| {
            [false, true].map(|neg| Number::finite(neg, coeffs[i % n], exps[i / n]))
        })
    }

    /// The same number with one digit more and with one digit less, if the
    /// format has them.
    fn cohort(&self, x: Number) -> impl Iterator<Item = Number> {
        let ten = U256::from(10);
        let mut all = vec![];
        if let Number::Finite { neg, coeff, exp } = x {
            if exp > self.etiny() && coeff <= self.nines() / ten {
                all.push(Number::finite(neg, coeff * ten, exp - 1));
            }
            if exp < self.etop() && coeff % ten == U256::ZERO {
                all.push(Number::finite(neg, coeff / ten, exp + 1));
            }
        }
        all.into_iter()
    }

    /// The conditions of adding an infinitesimal. They are raised only for
    /// an infinite, a subnormal or a zero result.
    fn conditions(&self, x: Number, y: Number, z: Number) -> Status {
        let inexact = Status::INEXACT | Status::ROUNDED;
        let signaling = |x| {
            matches!(
                x,
                Number::Nan {
                    signaling: true,
                    ..
                }
            )
        };
        if signaling(x) || signaling(y) {
            return Status::INVALID_OPERATION;
        }
        match (self.compare(x, y), z) {
            (None | Some(core::cmp::Ordering::Equal), _) => Status::EMPTY,
            (_, Number::Infinite { .. }) => inexact | Status::OVERFLOW,
            (_, Number::Finite { coeff, exp, .. }) => {
                let tiny = inexact | Status::UNDERFLOW | Status::SUBNORMAL;
                if coeff.is_zero() {
                    tiny | Status::CLAMPED
                } else if exp == self.etiny() && coeff < U256::from(self.ten(self.p - 1)) {
                    tiny
                } else {
                    Status::EMPTY
                }
            }
            (_, Number::Nan { .. }) => unreachable!("two ordered numbers"),
        }
    }
}

macro_rules! neighbors {
    ($($single:ident $toward:ident $t:ident;)+) => {$(
        /// One operand of every length at every kind of exponent, all special
        /// values and redundant words, and arbitrary bits.
        #[test]
        fn $single() {
            let m = $t::model();
            let bits = size_of::<$t>() * 8;
            let words = random().map(|x| x >> (256 - bits)).take(20_000 / SAMPLE);
            let numbers = m.finite().chain(m.boundaries()).map(|x| m.encode(x, $t::DPD));
            let redundant = m.redundant($t::DPD).into_iter().map(|(word, _)| word);
            for word in numbers.chain(redundant).chain(words) {
                let (a, x) = ($t::from_raw(word), m.decode(word, $t::DPD));
                let want = [false, true].map(|down| m.encode(m.neighbor(x, down), $t::DPD));
                assert_eq!([a.next_up().raw(), a.next_down().raw()], want, "{x:?}");
            }
        }

        /// Targets at, next to and away from each number, and every pair of
        /// special values, with the conditions of the context.
        #[test]
        fn $toward() {
            let m = $t::model();
            let check = |(left, x): (U256, Number), (right, y): (U256, Number)| {
                let (a, b) = ($t::from_raw(left), $t::from_raw(right));
                let z = m.toward(x, y);
                let want = m.encode(z, $t::DPD);
                assert_eq!(a.next_toward(b).raw(), want, "{x:?} {y:?}");
                let mut cx = InterchangeContext::default();
                assert_eq!(cx.next_toward(a, b).raw(), want, "{x:?} {y:?}");
                assert_eq!(cx.status(), m.conditions(x, y, z), "{x:?} {y:?}");
            };
            let word = |x| (m.encode(x, $t::DPD), x);
            let mut edges: Vec<_> = m.boundaries().into_iter().map(word).collect();
            edges.extend(m.redundant($t::DPD));
            for x in &edges {
                for y in &edges {
                    check(*x, *y);
                }
            }
            for (i, x) in m.finite().enumerate() {
                let same = m.cohort(x).flat_map(|y| [y, y.negated()]);
                let near = [m.neighbor(x, false), m.neighbor(x, true), x, x.negated()];
                for y in near.into_iter().chain(same) {
                    check(word(x), word(y));
                    check(word(y), word(x));
                }
                check(word(x), edges[i % edges.len()]);
                check(edges[i % edges.len()], word(x));
            }
            for [x, y, ..] in m.scattered().take(20_000 / SAMPLE) {
                check(word(x), word(y));
            }
        }
    )+};
}
neighbors! {
    next32 toward32 Bid32;
    next_packed32 toward_packed32 Dpd32;
    next64 toward64 Bid64;
    next_packed64 toward_packed64 Dpd64;
    next96 toward96 Bid96;
    next_packed96 toward_packed96 Dpd96;
    next128 toward128 Bid128;
    next_packed128 toward_packed128 Dpd128;
    next256 toward256 Bid256;
    next_packed256 toward_packed256 Dpd256;
}

macro_rules! constants {
    ($($t:ident)+) => {$({
        const ENDS: [$t; 6] = [
            $t::ONE.next_up(),
            $t::ONE.next_down(),
            $t::INFINITY.next_down(),
            $t::ZERO.next_toward($t::NEG_INFINITY),
            $t::ONE.next_toward($t::SNAN),
            $t::MAX.next_toward($t::INFINITY),
        ];
        let m = $t::model();
        let (one, payload) = (Number::finite(false, U256::from(1), 0), U256::ZERO);
        let want = [
            m.neighbor(one, false),
            m.neighbor(one, true),
            Number::finite(false, m.nines(), m.etop()),
            Number::finite(true, U256::from(1), m.etiny()),
            Number::Nan { neg: false, signaling: false, payload },
            Number::Infinite { neg: false },
        ];
        assert_eq!(ENDS.map(Word::raw), want.map(|x| m.encode(x, $t::DPD)));
    })+};
}

#[test]
fn constant_neighbors() {
    constants!(Bid32 Dpd32 Bid64 Dpd64 Bid96 Dpd96 Bid128 Dpd128 Bid256 Dpd256);
}
