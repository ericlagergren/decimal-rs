use div19::{BASE, DEFAULT, Plan, mul_tuned, mul_with_plan};
const TOOM: Plan = Plan {
    toom: 12,
    ..Plan::base(DEFAULT)
};
fn words(seed: &mut u64, n: usize) -> Vec<u64> {
    (0..n)
        .map(|_| {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            *seed % BASE
        })
        .collect()
}
fn check(a: &[u64], b: &[u64], p: Plan) {
    let n = a.len();
    let mut s = vec![u64::MAX; p.mul_space(n) + 2];
    let mut expected = vec![0; 2 * n];
    let mut got = vec![BASE; 2 * n];
    assert!(mul_tuned(a, b, &mut expected, &mut s, DEFAULT));
    s.fill(u64::MAX);
    assert!(mul_with_plan(a, b, &mut got, &mut s[1..=p.mul_space(n)], p));
    assert_eq!(expected, got, "width {n}");
    assert_eq!(s[0], u64::MAX);
    assert_eq!(s.last(), Some(&u64::MAX));
}
#[test]
fn odd_splits_negative_point_and_carries() {
    let mut seed = 93818;
    for n in (12..=140).chain([191, 192, 193, 256, 500, 997, 2048]) {
        let mut a = words(&mut seed, n);
        let mut b = words(&mut seed, n);
        check(&a, &b, TOOM);
        a.fill(BASE - 1);
        b.fill(BASE - 1);
        check(&a, &b, TOOM);
        let h = n.div_ceil(3);
        a.fill(0);
        a[h..2 * h].fill(BASE - 1);
        check(&a, &b, TOOM);
        b.fill(0);
        b[h] = 1;
        check(&a, &b, TOOM);
    }
}
const NTT: Plan = Plan { ntt: 2, ..TOOM };
#[test]
fn crt_and_transform_boundaries() {
    let mut seed = 71255;
    for n in [
        2, 3, 4, 5, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65, 127, 128, 129, 256, 257, 511, 512,
        513, 1024, 2049, 4096,
    ] {
        let mut a = words(&mut seed, n);
        let mut b = words(&mut seed, n);
        check(&a, &b, NTT);
        a.fill(BASE - 1);
        b.fill(BASE - 1);
        check(&a, &b, NTT);
        a.fill(0);
        a[n - 1] = 1;
        check(&a, &b, NTT);
    }
}

use div19::{Error, Reciprocal, div_rem, div_rem_with_plan, reciprocal_scratch_len};
const NEWTON: Plan = Plan {
    newton: 2,
    ntt: 64,
    ..TOOM
};
const CONST_ARITH: bool = {
    let mut a = [BASE - 1; 52];
    let mut s = [0; 1200];
    let mut q = [0; 27];
    let mut z = [0; 52];
    let b = [BASE - 1; 26];
    let mut buf = [0; 28];
    let ok = mul_with_plan(&b, &b, &mut z, &mut s, NTT)
        && z[26] == BASE - 2
        && mul_with_plan(&b, &b, &mut z, &mut s, TOOM)
        && z[26] == BASE - 2;
    match Reciprocal::new(&b, &mut buf, &mut s, NEWTON) {
        Ok(inv) => {
            ok && inv.div_rem(&mut a, &mut q, &mut s).is_ok()
                && q[26] == 1
                && q[0] == 1
                && a[0] == 0
        }
        Err(_) => false,
    }
};
#[test]
fn const_and_storage_contract() {
    assert!(std::hint::black_box(CONST_ARITH));
    let mut s = [7; 200];
    let mut storage = [9; 4];
    assert!(matches!(
        Reciprocal::new(&[1, 2], &mut storage[..3], &mut s, NEWTON),
        Err(Error::ShortScratch)
    ));
    assert!(matches!(
        Reciprocal::new(&[1, 2], &mut storage, &mut [], NEWTON),
        Err(Error::ShortScratch)
    ));
    assert!(matches!(
        Reciprocal::new(&[0], &mut storage, &mut s, NEWTON),
        Err(Error::ZeroDivisor)
    ));
    assert!(matches!(
        Reciprocal::new(&[BASE], &mut storage, &mut s, NEWTON),
        Err(Error::InvalidDigit)
    ));
    assert_eq!(s, [7; 200]);
    assert_eq!(storage, [9; 4]);
    assert_eq!(reciprocal_scratch_len(usize::MAX), usize::MAX);
}
#[test]
fn exact_inverse_and_barrett() {
    let mut seed = 681561;
    for n in [
        1, 2, 3, 8, 12, 23, 24, 25, 26, 31, 32, 47, 49, 63, 64, 65, 97, 129, 255, 256, 257, 513,
        1024,
    ] {
        let mut d = words(&mut seed, n);
        for style in 0..4 {
            match style {
                1 => d[n - 1] = 1,
                2 => {
                    d.fill(0);
                    d[n - 1] = 1;
                }
                3 => d.fill(BASE - 1),
                _ => {}
            }
            let mut buf = vec![BASE; n + 2];
            let mut s = vec![BASE; reciprocal_scratch_len(n)];
            let inv = Reciprocal::new(&d, &mut buf, &mut s, NEWTON).unwrap();
            let mut pow = vec![0; 2 * n + 1];
            pow[2 * n] = 1;
            let mut expected = vec![0; n + 2];
            div_rem(&mut pow, &d, &mut expected).unwrap();
            assert_eq!(inv.digits(), expected, "n={n},style={style}");
            for len in [n + 1, 2 * n, 3 * n + 1, 5 * n] {
                let mut a = words(&mut seed, len);
                if len == 2 * n && style > 1 {
                    a.fill(BASE - 1);
                }
                let mut r = a.clone();
                let mut q = vec![0; len - n + 1];
                let expected = div_rem(&mut r, &d, &mut q);
                let mut b = a.clone();
                let mut out = vec![BASE; q.len()];
                assert_eq!(inv.div_rem(&mut b, &mut out, &mut s), expected);
                assert_eq!(b, r);
                assert_eq!(out, q);
                let mut w = vec![BASE; NEWTON.div_space(len, n)];
                assert_eq!(
                    div_rem_with_plan(&mut a, &d, &mut out, &mut w, NEWTON),
                    expected
                );
                assert_eq!(a, r);
                assert_eq!(out, q);
            }
        }
    }
}

#[test]
fn auto_padding_and_short_scratch() {
    let mut seed = 8256;
    for n in [
        159, 160, 319, 320, 383, 384, 447, 448, 500, 512, 513, 514, 515, 516, 517, 575, 576, 703,
        704, 1025, 1028, 4097,
    ] {
        let a = words(&mut seed, n);
        let b = words(&mut seed, n);
        check(&a, &b, div19::PLAN);
        check(&vec![BASE - 1; n], &vec![BASE - 1; n], div19::PLAN);
    }
    let n = 513;
    let a = words(&mut seed, n);
    let mut expected = vec![0; 2 * n];
    let mut got = vec![0; 2 * n];
    assert!(mul_tuned(&a, &a, &mut expected, &mut [], DEFAULT));
    for space in [0, 1, 700, 1500, 4095, div19::PLAN.mul_space(n) - 1] {
        assert!(mul_with_plan(
            &a,
            &a,
            &mut got,
            &mut vec![BASE; space],
            div19::PLAN
        ));
        assert_eq!(expected, got);
    }
}

#[test]
fn long_dividend_dispatch_and_workspace_fallback() {
    let mut seed = 139277;
    let m = 2048;
    let n = 5 * m + 17;
    let d = words(&mut seed, m);
    let a = words(&mut seed, n);
    let mut q = vec![BASE; n - m + 1];
    let mut r = a.clone();
    let bz = Plan {
        newton: usize::MAX,
        ..div19::PLAN
    };
    let size = div19::PLAN.div_space(n, m);
    assert_eq!(size, reciprocal_scratch_len(m) + m + 2);
    assert_eq!(
        div19::PLAN.div_space(5 * m - 1, m),
        bz.div_space(5 * m - 1, m)
    );
    let mut s = vec![BASE; size];
    let result = div_rem_with_plan(&mut r, &d, &mut q, &mut s, bz).unwrap();
    for space in [size, size - 1] {
        let mut u = a.clone();
        let mut out = vec![BASE; q.len()];
        assert_eq!(
            div19::div_rem_with_scratch(&mut u, &d, &mut out, &mut s[..space]),
            Ok(result)
        );
        assert_eq!(u, r);
        assert_eq!(out, q);
    }
}

#[test]
fn inverse_padding_boundaries() {
    let p = div19::PLAN;
    for (m, blocks, expected) in [
        (2047, 12, false),
        (2048, 4, true),
        (2052, 4, true),
        (2053, 12, false),
        (2056, 12, false),
        (2057, 4, false),
        (2057, 12, true),
        (3583, 4, false),
        (3584, 4, true),
        (4096, 4, true),
    ] {
        assert_eq!(
            p.div_space((blocks + 1) * m, m) == reciprocal_scratch_len(m) + m + 2,
            expected
        );
    }
}
