use div19::{BASE as B, Error, div_rem, div_word};

const EXAMPLE: (u64, u64) = {
    let mut a = [1, 0, 1];
    let mut q = [0; 2];
    assert!(div_rem(&mut a, &[1, 1], &mut q).is_ok());
    (q[0], a[0])
};

#[test]
fn interface() {
    assert_eq!(EXAMPLE, (B - 1, 2));
    let mut a = [1, 2, 3];
    let mut q = [5; 3];
    for (v, e) in [
        (&[][..], Error::ZeroDivisor),
        (&[0, 0], Error::ZeroDivisor),
        (&[B, 9], Error::InvalidDigit),
    ] {
        assert_eq!(div_rem(&mut a, v, &mut q), Err(e));
    }
    assert_eq!(
        div_rem(&mut a, &[2], &mut q[..2]),
        Err(Error::ShortQuotient)
    );
    assert_eq!((a, q), ([1, 2, 3], [5; 3]));
    assert_eq!(div_rem(&mut [B], &[2], &mut q), Err(Error::InvalidDigit));
    assert_eq!(q, [5; 3]);
    assert_eq!(div_rem(&mut [], &[1], &mut []), Ok((0, 0)));
}

fn trimmed(a: &[u64]) -> &[u64] {
    &a[..a.iter().rposition(|&x| x != 0).map_or(0, |i| i + 1)]
}

// Uniqueness of Euclidean division. Reconstruction uses ordinary u128 / and %.
fn check(a: &[u64], v: &[u64]) {
    let mut r = a.to_vec();
    let mut out = vec![u64::MAX; a.len() + 2];
    let (n, m) = div_rem(&mut r, v, &mut out).unwrap();
    let q = trimmed(&out);
    let r = trimmed(&r);
    let v = trimmed(v);
    assert_eq!((n, m), (q.len(), r.len()));
    if v.len() == 1 {
        let mut words = vec![B; a.len() + 2];
        assert_eq!(
            div_word(a, v[0], &mut words),
            Ok(r.first().copied().unwrap_or(0))
        );
        assert_eq!(words, out);
    }
    assert!(
        q.iter().chain(r).all(|&x| x < B),
        "a={a:?} v={v:?} q={q:?} r={r:?}"
    );
    assert!(m < v.len() || (m == v.len() && r.iter().rev().lt(v.iter().rev())));
    let mut z = vec![0; n + v.len()];
    z[..m].copy_from_slice(r);
    for (i, &x) in q.iter().enumerate() {
        let mut c = 0;
        for (j, &y) in v.iter().enumerate() {
            let t = (x as u128) * (y as u128) + z[i + j] as u128 + c;
            z[i + j] = (t % B as u128) as u64;
            c = t / B as u128;
        }
        z[i + v.len()] = c as u64;
    }
    assert_eq!(trimmed(&z), trimmed(a), "v={v:?} q={q:?} r={r:?}");
}

#[test]
fn edges() {
    check(
        &[1, 2, 3, 9_172_264_145_521_920_460],
        &[751_182_062_617_125_525],
    );
    for d in [1, 2, 3, 7, 10, 100, 1 << 32, (1 << 63) - 1, 1 << 63, B - 1] {
        check(&[B - 1; 128], &[d]);
    }
    for m in 1..=40 {
        for h in [1, 2, 9, B / 2 - 1, B / 2, 1 << 63, B - 2, B - 1] {
            let mut v = vec![B - 1; m];
            v[m - 1] = h;
            check(&v, &v);
            let mut a = v.clone();
            a[0] -= 1;
            check(&a, &v); // Prefix equality and add-back for m >= 3.
            a.insert(0, B - 1);
            check(&a, &v);
            check(&vec![B - 1; m * 2], &v);
            v[..m - 1].fill(0);
            check(&vec![B - 1; m * 2], &v);
            check(&[0, 0], &v);
            check(&[2, 0, 0], &v);
        }
    }
    check(&[0, 0, 0, 1, 0, 0], &[1, 1, 0, 0]);
    // Prefix exactly one less than a binary shift boundary, q near B.
    for k in 0..=63 {
        let d = if k == 0 {
            B as u128
        } else {
            (1u128 << (63 + k)) + (1u128 << k) - 1
        };
        let v = [(d % B as u128) as u64, (d / B as u128) as u64];
        check(&[0, v[0], v[1]], &v);
        check(
            &[
                B - 1,
                ((d - 1) % B as u128) as u64,
                ((d - 1) / B as u128) as u64,
            ],
            &v,
        );
    }
}

#[test]
fn randomized() {
    let mut s = 0xb15b_5eed_119e_1255u64;
    let mut next = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    };
    let pool = [
        0,
        1,
        2,
        9,
        10,
        1 << 63,
        (1 << 63) - 1,
        B / 2,
        B / 2 - 1,
        B - 2,
        B - 1,
    ];
    for i in 0..100_000 {
        let m = 1 + next() as usize % 16;
        let n = next() as usize % 35;
        let mut digit = || {
            let x = next();
            if i % 2 == 0 {
                pool[x as usize % pool.len()]
            } else {
                x % B
            }
        };
        let mut v: Vec<_> = (0..m).map(|_| digit()).collect();
        let a: Vec<_> = (0..n).map(|_| digit()).collect();
        if trimmed(&v).is_empty() {
            v[0] = 1;
        }
        check(&a, &v);
    }
}
