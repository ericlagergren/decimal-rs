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
    let ntt = Plan {
        ntt: 2,
        adjust_padding: false,
        ..toom
    };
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
    if let Ok(phase) = std::env::var("PHASE") {
        large(phase == "verify");
        return;
    }
    let p = tune();
    println!("TUNED {p:?}");
}

use div19::{PLAN, Reciprocal, div_rem_with_plan, reciprocal_scratch_len};
fn divide_case(m: usize, blocks: usize, rng: &mut Rng, trials: usize, final_run: bool) {
    let n = (blocks + 1) * m;
    let mut original = vec![0; n];
    let mut quotient = vec![0; n - m + 1];
    let mut expected = vec![0; n];
    let mut eq = vec![0; n - m + 1];
    let mut storage = vec![0; m + 2];
    let mut s = vec![0; reciprocal_scratch_len(m) + m + 2];
    let mut costs = vec![vec![]; 5];
    let newton = Plan {
        newton: 2,
        newton_blocks: 1,
        ..PLAN
    };
    let bz = Plan {
        newton: usize::MAX,
        ..PLAN
    };
    let mut order = if final_run {
        vec![0, 1, 2, 3]
    } else {
        vec![0, 1, 2]
    };
    if final_run && m <= 8192 && blocks == 1 {
        order.push(4);
    }
    for i in 0..=trials {
        let a = rng.digits(n);
        let b = rng.digits(m);
        assert!(b[m - 1] != 0 && a[n - 1] != 0);
        let start = Instant::now();
        let inv = Reciprocal::new(black_box(&b), &mut storage, &mut s, PLAN).unwrap();
        let setup = start.elapsed().as_nanos();
        if i != 0 {
            println!("RAW,setup,{m},{blocks},0,{i},{setup}");
        }
        for j in (1..order.len()).rev() {
            order.swap(j, rng.word() as usize % (j + 1));
        }
        for (pos, &id) in order.iter().enumerate() {
            let start = Instant::now();
            original.copy_from_slice(black_box(&a));
            let result = match id {
                2 => inv.div_rem(&mut original, &mut quotient, &mut s),
                _ => div_rem_with_plan(
                    &mut original,
                    black_box(&b),
                    &mut quotient,
                    &mut s,
                    black_box(match id {
                        0 => bz,
                        1 => newton,
                        3 => PLAN,
                        _ => OLD,
                    }),
                ),
            };
            black_box(result.unwrap());
            black_box((&quotient, &original));
            let ns = start.elapsed().as_nanos();
            if pos == 0 {
                expected.copy_from_slice(&original);
                eq.copy_from_slice(&quotient);
            } else {
                assert!(
                    expected == original && eq == quotient,
                    "division {m} {blocks} {id}"
                );
            }
            if i != 0 {
                costs[id].push(ns as f64);
                println!("RAW,div,{m},{blocks},{id},{i},{ns}");
            }
        }
    }
    let mut speed = [0.; 5];
    for (id, t) in costs.iter().enumerate() {
        if t.is_empty() {
            continue;
        }
        speed[id] = median(
            &costs[0]
                .iter()
                .zip(t)
                .map(|(x, y)| x / y)
                .collect::<Vec<_>>(),
        );
        eprintln!("div,{m},{blocks},{id},{:.2},{:.6}", median(t), speed[id]);
    }
    println!(
        "DIV {n}/{m} BZ={:.1}us Newton={:.3} prepared={:.3} auto={:.3} old={:.3}",
        median(&costs[0]) / 1000.,
        speed[1],
        speed[2],
        speed[3],
        speed[4]
    );
}
fn large(final_run: bool) {
    println!("EVALUATED {PLAN:?}");
    let mut rng = Rng(if final_run {
        0xab92173f223d157
    } else {
        0x870b33f596d77
    });
    let toom = Plan {
        ntt: usize::MAX,
        ..PLAN
    };
    let ntt = Plan {
        ntt: 2,
        adjust_padding: false,
        ..PLAN
    };
    for n in [
        128, 160, 192, 256, 257, 320, 384, 448, 500, 512, 513, 576, 640, 704, 768, 1000, 1024,
        1025, 1152, 1536, 2000, 2048, 2049, 4096, 4097, 8192, 16384,
    ] {
        let s = mul_case(
            n,
            &mut rng,
            &[OLD, toom, ntt, PLAN],
            if n > 4096 { 7 } else { 15 },
            "mul",
        );
        println!(
            "MUL {n} toom={:.3} ntt={:.3} auto={:.3}",
            1. / s[1],
            1. / s[2],
            1. / s[3]
        );
    }
    for n in [
        256, 500, 512, 513, 768, 1024, 1025, 1536, 2000, 2048, 2049, 3072, 4096, 4097, 6144, 8192,
        8193, 16384, 16385, 32768,
    ] {
        divide_case(n, 1, &mut rng, if n > 8192 { 7 } else { 13 }, final_run);
    }
    for n in [
        512, 1024, 2048, 2052, 2053, 2056, 2057, 2112, 2304, 2560, 3072, 3584, 3840, 4096, 4097,
        4101, 4105, 4608, 6144, 7168, 8192, 8197, 16384,
    ] {
        for blocks in [4, 12] {
            divide_case(n, blocks, &mut rng, if n > 4096 { 5 } else { 9 }, final_run);
        }
    }
}
