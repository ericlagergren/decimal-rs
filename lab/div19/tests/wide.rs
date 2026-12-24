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
