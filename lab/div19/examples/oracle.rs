//! Read one pair of comma-separated little-endian arrays per line.
//! Compare the resulting output with Python integers using oracle.py.
use div19::{Tuning, div_rem_tuned, div_scratch_len};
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
        let mut s = vec![u64::MAX; div_scratch_len(u.len(), v.len())];
        let (n, m) = div_rem_tuned(
            &mut u,
            &v,
            &mut q,
            &mut s,
            Tuning {
                karatsuba: 8,
                recursive: 8,
                truncated: 8,
            },
        )
        .unwrap();
        writeln!(out, "[{:?},{:?}]", &q[..n], &u[..m])?;
    }
    out.flush()
}
