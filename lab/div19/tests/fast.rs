use div19::{
    BASE, DEFAULT, Error, Tuning, div_rem, div_rem_tuned, div_scratch_len, mul_scratch_len,
    mul_tuned,
};
const FORCE: Tuning = Tuning {
    karatsuba: 8,
    recursive: 8,
    truncated: 8,
};
const CT: bool = {
    let mut a = [BASE - 1; 48];
    let b = [BASE - 1; 32];
    let mut q = [0; 17];
    let mut w = [0; div_scratch_len(48, 32)];
    let mut z = [0; 64];
    let mut s = [0; mul_scratch_len(32)];
    mul_tuned(&b, &b, &mut z, &mut s, FORCE)
        && z[0] == 1
        && z[32] == BASE - 2
        && div_rem_tuned(&mut a, &b, &mut q, &mut w, FORCE).is_ok()
        && q[16] == 1
        && a[15] == BASE - 1
        && a[16] == 0
};
fn digits(seed: &mut u64, n: usize) -> Vec<u64> {
    (0..n)
        .map(|_| {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            *seed % BASE
        })
        .collect()
}
fn check(a: &[u64], v: &[u64]) {
    let mut r = a.to_vec();
    let mut q = vec![0; a.len() + 2];
    let expected = div_rem(&mut r, v, &mut q).unwrap();
    let n = div_scratch_len(a.len(), v.len());
    let mut s = vec![BASE; n + 2];
    for (t, size) in [(FORCE, n), (DEFAULT, n), (FORCE, n.saturating_sub(1))] {
        let mut actual = a.to_vec();
        let mut out = vec![BASE; q.len()];
        let got = div_rem_tuned(&mut actual, v, &mut out, &mut s[1..size + 1], t).unwrap();
        assert_eq!(got, expected, "{} / {}", a.len(), v.len());
        assert_eq!(out, q);
        assert_eq!(actual, r);
        assert_eq!((s[0], s[n + 1]), (BASE, BASE));
    }
}
#[test]
fn compile_time_and_errors() {
    assert!(std::hint::black_box(CT));
    let mut a = [1; 16];
    let mut q = [2; 9];
    let mut s = [3; 256];
    assert_eq!(
        div_rem_tuned(&mut a, &[0; 8], &mut q, &mut s, FORCE),
        Err(Error::ZeroDivisor)
    );
    assert_eq!(
        div_rem_tuned(&mut a, &[BASE; 8], &mut q, &mut s, FORCE),
        Err(Error::InvalidDigit)
    );
    assert_eq!(
        div_rem_tuned(&mut a, &[1; 7], &mut q, &mut s, FORCE),
        Err(Error::ShortQuotient)
    );
    assert_eq!(a, [1; 16]);
    assert_eq!(q, [2; 9]);
    assert_eq!(s, [3; 256]);
    assert_eq!(mul_scratch_len(usize::MAX), usize::MAX);
    assert_eq!(div_scratch_len(usize::MAX, usize::MAX / 2), usize::MAX);
    check(&[0; 48], &[1, 0]);
    check(&[1; 48], &[1, 0]);
}
#[test]
fn odd_products_and_carries() {
    let mut seed = 778334;
    for n in 0..=131 {
        for h in 0..3 {
            let mut a = digits(&mut seed, n);
            let mut b = digits(&mut seed, n);
            if h == 1 {
                a.fill(BASE - 1);
                b.fill(BASE - 1);
            }
            if h == 2 {
                a[..n.div_ceil(2)].fill(0);
                b[n.div_ceil(2)..].fill(0);
            }
            let mut z = vec![BASE; 2 * n];
            let mut s = vec![BASE; mul_scratch_len(n)];
            assert!(mul_tuned(&a, &b, &mut z, &mut s, FORCE));
            let mut y = vec![0; 2 * n];
            for (i, &x) in a.iter().enumerate() {
                let mut c = 0;
                for (j, &w) in b.iter().enumerate() {
                    let p = x as u128 * w as u128 + c + y[i + j] as u128;
                    y[i + j] = (p % BASE as u128) as u64;
                    c = p / BASE as u128;
                }
                y[i + n] = c as u64;
            }
            assert_eq!(z, y);
            assert!(mul_tuned(&a, &b, &mut z, &mut [], FORCE));
            assert_eq!(z, y);
        }
    }
}
#[test]
fn clamp_borrow_and_normalization_edges() {
    let mut seed = 533;
    for m in [16, 17, 31, 32, 63, 64, 129, 256, 500] {
        for k in [8, m / 2, m - 1, m, 2 * m + 1] {
            let mut v = digits(&mut seed, m);
            for top in [1, BASE / 2, BASE - 1] {
                v[m - 1] = top;
                let mut a = vec![0; m + k];
                a[k..].copy_from_slice(&v);
                check(&a, &v);
                a[k] -= 1;
                a[..k].fill(BASE - 1);
                check(&a, &v);
                a.fill(BASE - 1);
                check(&a, &v);
                // Exercise a shifted exact multiple minus one.
                a.fill(0);
                a[k - 1..][..m].copy_from_slice(&v);
                a[k - 1] -= 1;
                check(&a, &v);
            }
        }
    }
}
#[test]
fn randomized_shapes() {
    let mut seed = 775990;
    for i in 1..=1800 {
        let m = 8 + (seed as usize) % 142;
        let mut v = digits(&mut seed, m);
        let mut a = digits(&mut seed, m + 1 + (i * 997 % (m * 3)));
        if i % 5 == 0 {
            v[m - 1] = 1;
        }
        if i % 7 == 0 {
            v.push(0);
            a.push(0);
        }
        check(&a, &v);
    }
}

#[test]
fn published_shapes_and_default_api() {
    let mut seed = 0x7219a812d;
    for (m, k) in [
        (48, 48),
        (500, 23),
        (500, 64),
        (500, 500),
        (2000, 128),
        (2000, 2000),
        (193, 1037),
    ] {
        let mut v = digits(&mut seed, m);
        v[m - 1] = 1;
        let mut u = digits(&mut seed, m + k);
        let mut reference = u.clone();
        let mut q = vec![0; k + 1];
        let mut expected = q.clone();
        let lengths = div_rem(&mut reference, &v, &mut expected);
        let mut s = vec![BASE; div_scratch_len(u.len(), v.len())];
        assert_eq!(
            div19::div_rem_with_scratch(&mut u, &v, &mut q, &mut s),
            lengths
        );
        assert_eq!(u, reference);
        assert_eq!(q, expected);
    }
}

#[test]
fn guard_carry_and_single_addback() {
    // A=(B^k-1)*V-1 forces a decrement after the truncated estimate.
    // A=B^k*V-1 saturates the prefix and carries through D + B^k-1.
    for k in [8, 17, 40, 64, 100] {
        let m = 4 * k + 3;
        let v = vec![BASE - 1; m];
        let mut a = vec![0; m + k];
        a[k..].fill(BASE - 1);
        a[k] -= 1;
        a[..k].fill(BASE - 1);
        check(&a, &v);
        // (B^k-1)(B^m-1)-1 = B^(m+k)-B^m-B^k.
        a.fill(0);
        a[k..].fill(BASE - 1);
        a[m] -= 1;
        check(&a, &v);
        // The many lower zeroes exercise debt through both subtraction passes.
        let mut a = vec![0; m + k];
        a[m + k - 1] = 1;
        check(&a, &v);
    }
}
