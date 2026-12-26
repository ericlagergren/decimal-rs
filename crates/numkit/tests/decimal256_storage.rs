//! Compare dense, sparse and adaptive states at the exponent limits.
use numkit::{
    Bid256, BorrowedDot, BorrowedSum, ConversionError, Dpd256, Rounding, SparseDot, SparseSum,
};

const MODES: [Rounding; 10] = [
    Rounding::HalfEven,
    Rounding::HalfDown,
    Rounding::HalfCeiling,
    Rounding::HalfFloor,
    Rounding::HalfUp,
    Rounding::Up,
    Rounding::Down,
    Rounding::Floor,
    Rounding::Ceiling,
    Rounding::ZeroFiveUp,
];

#[test]
fn atomic_capacity_checks() {
    let mut words = [3; 8];
    assert!(matches!(
        BorrowedSum::<Bid256>::new(&mut words),
        Err(ConversionError::Range)
    ));
    assert_eq!(words, [3; 8]);
    let mut x = SparseSum::<Bid256, 1>::new();
    x.push(Bid256::ONE).unwrap();
    let before = x.finish_round(Rounding::Floor);
    let far = Bid256::MAX;
    assert_eq!(x.push(far), Err(ConversionError::Range));
    let mut more = SparseSum::<Bid256>::new();
    more.push(far).unwrap();
    assert_eq!(x.merge(&more), Err(ConversionError::Range));
    assert_eq!(x.push(Bid256::NAN), Err(ConversionError::NonFinite));
    assert_eq!(x.len(), 1);
    assert_eq!(x.finish_round(Rounding::Floor), before);
    x.clear();
    assert_eq!(x.mean_round(Rounding::Up), Err(ConversionError::Invalid));
    let mut d = SparseDot::<Dpd256, 0>::new();
    d.add_product(-Dpd256::ZERO, Dpd256::ONE).unwrap();
    assert_eq!(
        d.add_product(Dpd256::ONE, Dpd256::ONE),
        Err(ConversionError::Range)
    );
    assert_eq!(
        d.add_product(Dpd256::ZERO, Dpd256::INFINITY),
        Err(ConversionError::NonFinite)
    );
    assert!(d.finish_round(Rounding::HalfEven).0.is_sign_negative());
    assert_eq!(d.len(), 1);
}

#[test]
fn maximal_count() {
    let mut v = SparseSum::<Bid256>::new();
    v.push(Bid256::MAX).unwrap();
    let mut result = v.clone();
    for _ in 0..63 {
        v.merge(&v.clone()).unwrap();
        result.merge(&v).unwrap();
    }
    assert_eq!(result.len(), u64::MAX);
    assert_eq!(result.push(Bid256::MIN), Err(ConversionError::Range));
    assert_eq!(
        result.mean_round(Rounding::HalfEven).unwrap().0,
        Bid256::MAX
    );
}

#[test]
fn borrowed_small_stack() {
    use std::sync::Mutex;
    static STORAGE: Mutex<[i64; BorrowedDot::<Bid256>::WORDS]> =
        Mutex::new([0; BorrowedDot::<Bid256>::WORDS]);
    std::thread::Builder::new()
        .stack_size(128 << 10)
        .spawn(|| {
            let mut guard = STORAGE.lock().unwrap();
            let mut d = BorrowedDot::<Bid256>::new(guard.as_mut()).unwrap();
            d.add_product(Bid256::MAX, Bid256::MAX).unwrap();
            d.add_product(Bid256::ONE, Bid256::ONE).unwrap();
            d.add_product(Bid256::MIN, Bid256::MAX).unwrap();
            assert_eq!(d.finish_round(Rounding::HalfEven).0, Bid256::ONE);
            d.clear();
            assert!(d.is_empty());
            assert_eq!(d.finish_round(Rounding::HalfEven).0, Bid256::ZERO);
        })
        .unwrap()
        .join()
        .unwrap();
}

macro_rules! compare {
    ($name:ident,$t:ty) => {
        #[test]
        fn $name() {
            type T = $t;
            let mut buf = vec![99; BorrowedSum::<T>::WORDS + 1];
            let mut scratch = vec![7; BorrowedSum::<T>::WORDS];
            let mut dot = vec![9; BorrowedDot::<T>::WORDS];
            let mut rhs = vec![5; BorrowedDot::<T>::WORDS];
            let max = T::MAX;
            let tiny = T::MIN_POSITIVE_SUBNORMAL;
            let one = T::ONE;
            let zero = T::parse_quantum("-0.00").unwrap();
            let cases = [
                [(max, max), (one, one), (-max, max)],
                [(max, max), (tiny, tiny), (-max, max)],
                [(one, one), (-tiny, one), (tiny, -one)],
                [(zero, one), (zero, one), (zero, one)],
                [(one, one), (-one, one), (T::ZERO, zero)],
                [(max, max), (max, max), (tiny, tiny)],
            ];
            for values in cases {
                let mut a = BorrowedSum::<T>::new(&mut buf).unwrap();
                let mut b = BorrowedSum::<T>::new(&mut scratch).unwrap();
                let mut x = BorrowedDot::<T>::new(&mut dot).unwrap();
                let mut y = BorrowedDot::<T>::new(&mut rhs).unwrap();
                let mut s = SparseSum::<T>::new();
                let mut d = SparseDot::<T>::new();
                for (i, (u, v)) in values.into_iter().enumerate() {
                    if i == 0 {
                        b.push(u).unwrap();
                        y.add_product(u, v).unwrap();
                    } else {
                        a.push(u).unwrap();
                        x.add_product(u, v).unwrap();
                    }
                    s.push(u).unwrap();
                    d.add_product(u, v).unwrap();
                }
                a.merge(&b).unwrap();
                x.merge(&y).unwrap();
                assert_eq!((a.len(), x.len(), b.len(), y.len()), (3, 3, 1, 1));
                let bits = |(v, f): (T, numkit::Status)| (v.to_bits(), f);
                for r in MODES {
                    assert_eq!(bits(s.finish_round(r)), bits(a.finish_round(r)));
                    assert_eq!(bits(d.finish_round(r)), bits(x.finish_round(r)));
                    let avg = T::mean_round(&values.map(|v| v.0), r).unwrap();
                    assert_eq!(bits(s.mean_round(r).unwrap()), bits(avg));
                    assert_eq!(bits(a.mean_round(r).unwrap()), bits(avg));
                }
                a.clear();
                assert_eq!(a.mean_round(Rounding::Up), Err(ConversionError::Invalid));
            }
            assert_eq!(buf.last(), Some(&99));
        }
    };
}
compare!(bid, Bid256);
compare!(dpd, Dpd256);
