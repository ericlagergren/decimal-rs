//! Paired native benchmarks for the large coefficient kernels.
use div19::{DEFAULT, Plan, mul_with_plan};
use std::{hint::black_box, time::Instant};
const OLD: Plan = Plan::base(DEFAULT);
struct Rng(u64);
impl Rng {
    fn word(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn digits(&mut self, n: usize) -> Vec<u64> {
        (0..n)
            .map(|_| {
                loop {
                    let x = self.word();
                    if x <= div19::BASE {
                        break x - 1;
                    }
                }
            })
            .collect()
    }
}
fn median(v: &[f64]) -> f64 {
    let mut t = v.to_vec();
    t.sort_by(f64::total_cmp);
    t[t.len() / 2]
}
fn mul_case(n: usize, rng: &mut Rng, plans: &[Plan], trials: usize, stage: &str) -> Vec<f64> {
    let mut s = vec![0; 16 * n];
    let mut out = vec![0; 2 * n];
    let mut check = out.clone();
    let mut elapsed = vec![vec![]; plans.len()];
    let reps = (16000 / (n * n)).clamp(1, 16);
    let mut order: Vec<_> = (0..plans.len()).collect();
    for i in 0..=trials {
        let x = rng.digits(n);
        let y = rng.digits(n);
        for j in (1..order.len()).rev() {
            order.swap(j, rng.word() as usize % (j + 1));
        }
        for (pos, &id) in order.iter().enumerate() {
            let start = Instant::now();
            for _ in 0..reps {
                assert!(mul_with_plan(
                    black_box(&x),
                    black_box(&y),
                    &mut out,
                    &mut s,
                    black_box(plans[id])
                ));
                black_box(&out);
            }
            let ns = start.elapsed().as_nanos() as f64 / reps as f64;
            if pos == 0 {
                check.copy_from_slice(&out);
            } else {
                assert!(check == out, "product failed {stage} {n} {id}");
            }
            if i != 0 {
                elapsed[id].push(ns);
                println!("RAW,{stage},{n},0,{id},{i},{ns:.2}");
            }
        }
    }
    let mut scores = Vec::new();
    for (id, v) in elapsed.iter().enumerate() {
        let ratio = median(
            &v.iter()
                .zip(&elapsed[0])
                .map(|(x, y)| x / y)
                .collect::<Vec<_>>(),
        );
        eprintln!("{stage},{n},0,{id},{:.2},{ratio:.6}", median(v));
        scores.push(ratio);
    }
    scores
}
fn tune() -> Plan {
    let mut rng = Rng(0xe8daff004900a43);
    let cuts = [
        usize::MAX,
        48,
        64,
        96,
        128,
        160,
        192,
        256,
        320,
        384,
        512,
        768,
        1024,
    ];
    let sizes = [
        64, 96, 128, 160, 192, 224, 256, 320, 384, 500, 512, 640, 768, 1000, 1024, 1536, 2000,
        2048, 3072, 4096,
    ];
    let plans = cuts.map(|toom| Plan { toom, ..OLD });
    let mut scores = [0.; 13];
    for n in sizes {
        for (t, x) in scores
            .iter_mut()
            .zip(mul_case(n, &mut rng, &plans, 9, "toom"))
        {
            *t += x.ln();
        }
    }
    let min = scores.iter().copied().fold(f64::INFINITY, f64::min);
    let mut choice = 0;
    for (i, s) in scores.iter().enumerate() {
        let cost = (*s / sizes.len() as f64).exp();
        println!("SCORE toom {} {cost:.5}", cuts[i]);
        if ((*s - min) / sizes.len() as f64).exp() <= 1.015 {
            choice = i;
        }
    }
    let toom = plans[choice];
    println!("PICK toom {}", toom.toom);
    let ntt = Plan { ntt: 2, ..toom };
    let mut pairs = vec![];
    for n in [
        512, 768, 1024, 1025, 1536, 2048, 2049, 3072, 4096, 4097, 6144, 8192, 8193, 12288, 16384,
        16385, 24576, 32768, 32769, 49152, 65536,
    ] {
        let s = mul_case(
            n,
            &mut rng,
            &[toom, ntt],
            if n > 16384 { 5 } else { 9 },
            "ntt",
        )[1];
        println!("NTT {n} speed {:.3}", 1. / s);
        pairs.push((n, s));
    }
    let mut threshold = usize::MAX;
    for &(n, s) in pairs.iter().rev() {
        if s > 0.97 {
            break;
        }
        threshold = n;
    }
    println!("PICK ntt {threshold}");
    Plan {
        ntt: threshold,
        ..toom
    }
}
fn main() {
    println!("ARCH {}", std::env::consts::ARCH);
    let p = tune();
    println!("TUNED {p:?}");
}
