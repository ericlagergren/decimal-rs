//! Read one pair of comma-separated little-endian arrays per line.
//! Compare the resulting output with Python integers using oracle.py.
use div19::{PLAN, Plan, Tuning, div_rem_with_plan};
use std::io::{self, BufRead, Write};
fn parse(s: &str) -> Vec<u64> {
    s.split(',').map(|x| x.parse().unwrap()).collect()
}
fn main() -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let line = line?;
        let (a, b) = line.split_once(' ').unwrap();
        let mut u = parse(a);
        let v = parse(b);
        let mut q = vec![0; u.len()];
        let forced = Plan {
            small: Tuning {
                karatsuba: 8,
                recursive: 8,
                truncated: 8,
            },
            toom: 12,
            ntt: 64,
            adjust_padding: false,
            newton: 2,
            newton_blocks: 1,
        };
        let mut a = u.clone();
        let mut check = q.clone();
        let mut s = vec![
            u64::MAX;
            forced
                .div_space(u.len(), v.len())
                .max(PLAN.div_space(u.len(), v.len()))
        ];
        let (n, m) = div_rem_with_plan(&mut u, &v, &mut q, &mut s, forced).unwrap();
        assert_eq!(
            div_rem_with_plan(&mut a, &v, &mut check, &mut s, PLAN),
            Ok((n, m))
        );
        assert_eq!(a, u);
        assert_eq!(check, q);
        writeln!(out, "[{:?},{:?}]", &q[..n], &u[..m])?;
    }
    out.flush()
}
