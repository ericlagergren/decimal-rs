//! Interleaved tuning sweeps followed by a separate comparison corpus.
use div19::{BASE, Tuning, div_rem_tuned, div_scratch_len, mul_scratch_len, mul_tuned};
use std::{hint::black_box, time::Instant};
const OFF: usize = usize::MAX;
const DISABLED: Tuning = Tuning {
    karatsuba: OFF,
    recursive: OFF,
    truncated: OFF,
};

fn next(s: &mut u64) -> u64 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    *s
}
fn digits(s: &mut u64, n: usize) -> Vec<u64> {
    let mut a = vec![0; n];
    for x in &mut a {
        loop {
            let d = next(s);
            if d <= BASE {
                *x = d - 1;
                break;
            }
        }
    }
    if a[n - 1] == 0 {
        a[n - 1] = 1;
    }
    a
}

struct Case {
    a: Vec<u64>,
    b: Vec<u64>,
    q: Vec<u64>,
    r: Vec<u64>,
    s: Vec<u64>,
}
impl Case {
    fn new(seed: &mut u64, m: usize, k: usize) -> Self {
        Self {
            a: digits(seed, m + k),
            b: digits(seed, m),
            q: vec![0; k + 1],
            r: vec![0; (m + k).max(2 * m)],
            s: vec![0; div_scratch_len(m + k, m).max(mul_scratch_len(m))],
        }
    }
    #[inline(never)]
    fn run(&mut self, t: Tuning) {
        if self.a.len() == self.b.len() {
            assert!(mul_tuned(&self.a, &self.b, &mut self.r, &mut self.s, t));
        } else {
            let r = &mut self.r[..self.a.len()];
            r.copy_from_slice(&self.a);
            black_box(div_rem_tuned(r, &self.b, &mut self.q, &mut self.s, t).unwrap());
        }
        black_box((&self.q, &self.r));
    }
}
fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(f64::total_cmp);
    let n = xs.len();
    (xs[n / 2] + xs[(n - 1) / 2]) * 0.5
}
fn sweep(
    stage: &str,
    shapes: &[(usize, usize)],
    configs: &[(usize, Tuning)],
    trials: usize,
    seed: &mut u64,
) -> usize {
    let count = configs.len();
    let mut total = vec![0.; count];
    for &(m, k) in shapes {
        let mut times = vec![vec![]; count];
        let reps = (36_000 / (m * if k == 0 { m } else { k })).clamp(1, 96);
        let mut order: Vec<_> = (0..count).collect();
        for pair in 0..=trials {
            let mut c = Case::new(seed, m, k);
            c.run(DISABLED);
            let expected = (c.q.clone(), c.r.clone());
            for j in (1..count).rev() {
                let i = next(seed) as usize % (j + 1);
                order.swap(i, j);
            }
            for &i in &order {
                let start = Instant::now();
                for _ in 0..reps {
                    c.run(black_box(configs[i].1));
                }
                let ns = start.elapsed().as_nanos() as f64 / reps as f64;
                assert_eq!(c.q, expected.0);
                assert_eq!(c.r, expected.1);
                if pair > 0 {
                    times[i].push(ns);
                }
            }
        }
        for i in 0..count {
            let ratio = median(times[i].iter().zip(&times[0]).map(|(a, b)| a / b).collect());
            total[i] += ratio.ln();
            let label = configs[i].0;
            let ns = median(times[i].clone());
            eprintln!("{stage},{m},{k},{label},{ns:.3},{ratio:.6}");
            if stage == "holdout" && i == 1 {
                println!(
                    "CHECK {}/{} direct={:.2}us auto={:.2}us speed={:.3}",
                    m + k,
                    m,
                    median(times[0].clone()) / 1000.,
                    ns / 1000.,
                    1. / ratio
                );
            }
            for (trial, t) in times[i].iter().enumerate() {
                println!("RAW,{stage},{m},{k},{label},{trial},{t:.2}");
            }
        }
    }
    let scores: Vec<_> = total
        .into_iter()
        .map(|x| (x / shapes.len() as f64).exp())
        .collect();
    let best = scores.iter().copied().fold(f64::INFINITY, f64::min);
    let mut choice = 0;
    for (i, &score) in scores.iter().enumerate() {
        println!("SCORE {stage} {} {score:.5}", configs[i].0);
        if score <= 1.02 * best {
            choice = configs[i].0;
        }
    }
    println!("PICK {stage} {choice}");
    choice
}
fn main() {
    println!("ARCH {}", std::env::consts::ARCH);
    let mut seed = 0xca3f1092b7a5416du64;
    let mut cfg = DISABLED;
    let mut shapes = vec![];
    for m in [
        16, 20, 24, 28, 32, 40, 48, 56, 64, 80, 96, 113, 128, 160, 192, 225, 256, 320, 384, 500,
        512,
    ] {
        shapes.push((m, 0));
    }
    let cuts = [OFF, 8, 10, 12, 16, 20, 24, 28, 32, 40, 48, 56, 64, 80, 96];
    cfg.karatsuba = sweep(
        "kar",
        &shapes,
        &cuts.map(|x| {
            (
                x,
                Tuning {
                    karatsuba: x,
                    ..cfg
                },
            )
        }),
        31,
        &mut seed,
    );
    shapes.clear();
    for m in [
        32, 48, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 500, 512, 768, 1024,
    ] {
        shapes.push((m, m));
        shapes.push((m, m * 3 / 4));
    }
    let cuts = [
        OFF, 16, 24, 32, 48, 64, 80, 96, 112, 128, 160, 192, 256, 320, 384, 512,
    ];
    cfg.recursive = sweep(
        "bz",
        &shapes,
        &cuts.map(|x| {
            (
                x,
                Tuning {
                    recursive: x,
                    ..cfg
                },
            )
        }),
        31,
        &mut seed,
    );
    shapes.clear();
    for k in [
        8, 12, 16, 20, 24, 32, 40, 48, 64, 80, 96, 128, 160, 192, 256,
    ] {
        for m in [2 * k, 4 * k + 3, 8 * k] {
            shapes.push((m, k));
        }
    }
    let cuts = [
        OFF, 8, 12, 16, 20, 24, 32, 40, 48, 64, 80, 96, 128, 160, 192, 256,
    ];
    cfg.truncated = sweep(
        "short",
        &shapes,
        &cuts.map(|x| {
            (
                x,
                Tuning {
                    truncated: x,
                    ..cfg
                },
            )
        }),
        31,
        &mut seed,
    );
    println!("TUNED {cfg:?}");
    let mut seed = 0x341a0f993cfba59d;
    let hold = [
        (48, 48),
        (64, 64),
        (128, 128),
        (192, 192),
        (256, 256),
        (500, 500),
        (512, 512),
        (1024, 1024),
        (2000, 2000),
        (2048, 2048),
        (500, 23),
        (500, 64),
        (500, 128),
        (1024, 32),
        (2000, 23),
        (2000, 128),
        (2000, 250),
        (2000, 500),
        (501, 300),
        (384, 1153),
    ];
    if std::env::var_os("VERIFY_DEFAULT").is_some() {
        cfg = div19::DEFAULT;
    }
    println!("EVALUATED {cfg:?}");
    sweep("holdout", &hold, &[(0, DISABLED), (1, cfg)], 31, &mut seed);
}
