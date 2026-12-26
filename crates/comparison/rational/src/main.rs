//! Benchmark exact fractions and integer backends on a shared input corpus.
//!
//! Generate corpus.tsv with generate.py before running this binary. Validate
//! results against the supplied reference values before timing. Pipe the
//! CSV output through summarize.py to compare workloads separately.
extern crate alloc;
#[cfg(test)]
use numkit::BigInt;
use numkit::BigUint;
use malachite_base::num::arithmetic::traits::Gcd;
use malachite_nz::natural::Natural;

mod backend;
#[allow(dead_code)]
#[path = "../../../numkit/src/cancel.rs"]
mod cancel;
mod half;
#[path = "../../../numkit/src/rational/lehmer.rs"]
mod lehmer;

use std::{ffi::CString, hint::black_box, time::Instant};

use numkit::{Rational as R, Rational32, Rational64, Rational128, Rational256};
use malachite_q::Rational as M;

unsafe extern "C" {
    fn run_gcd(which: i32, rounds: i32);
    fn check_gcd(i: i32, expected: *const std::ffi::c_char);
    // SAFETY: the single benchmark thread initializes the C arrays once.
    fn setup();
    // SAFETY: all tasks have finished and each C object is cleared once.
    fn cleanup();
    fn set_input(i: i32, x: *const std::ffi::c_char, y: *const std::ffi::c_char);
    fn run_c(lib: i32, op: i32, rounds: i32, fresh: i32);
    fn check_c(i: i32, op: i32, expected: *const std::ffi::c_char);
}
const LEN: usize = 32;
struct Task<'a> {
    name: &'static str,
    rounds: usize,
    op: Box<dyn Fn(usize) + 'a>,
}
fn add<'a>(tasks: &mut Vec<Task<'a>>, name: &'static str, op: impl Fn(usize) + 'a) {
    tasks.push(Task {
        name,
        rounds: 1,
        op: Box::new(op),
    });
}
fn rust<'a, T, V: std::fmt::Display>(
    tasks: &mut Vec<Task<'a>>,
    name: &'static str,
    inputs: &'a [(T, T)],
    expected: &[&str],
    f: impl Fn(&T, &T) -> V + 'a,
) {
    if inputs.is_empty() {
        return;
    }
    assert_eq!(inputs.len(), LEN);
    for ((a, b), want) in inputs.iter().zip(expected) {
        assert_eq!(f(a, b).to_string(), *want, "{name}");
    }
    add(tasks, name, move |rounds| {
        for _ in 0..rounds {
            for (a, b) in inputs {
                black_box(f(black_box(a), black_box(b)));
            }
        }
    });
}
fn parse<T: std::str::FromStr>(rows: &[Vec<&str>], yes: bool) -> Vec<(T, T)>
where
    T::Err: std::fmt::Debug,
{
    if !yes {
        return vec![];
    }
    rows.iter()
        .map(|r| (r[2].parse().unwrap(), r[3].parse().unwrap()))
        .collect()
}
fn measure(kind: &str, k: u32, op: &str, mut tasks: Vec<Task<'_>>) {
    for task in &mut tasks {
        loop {
            let t = Instant::now();
            (task.op)(task.rounds);
            if t.elapsed().as_micros() >= 1500 {
                break;
            }
            task.rounds *= 2;
        }
    }
    // Rotate the starting library each round, alternating traversal direction.
    for batch in 0..11 {
        tasks.rotate_left(1);
        for i in 0..tasks.len() {
            let task = &tasks[if batch % 2 == 0 {
                i
            } else {
                tasks.len() - 1 - i
            }];
            let t = Instant::now();
            (task.op)(task.rounds);
            let ns = t.elapsed().as_nanos();
            let count = task.rounds * LEN;
            println!(
                "{kind},{k},{op},{},{batch},{count},{ns},{:.5}",
                task.name,
                ns as f64 / count as f64
            );
        }
    }
}
fn main() {
    unsafe {
        // SAFETY: the single benchmark thread initializes the C arrays once.
        setup();
    }
    let text = std::fs::read_to_string("corpus.tsv").unwrap();
    let rows: Vec<_> = text
        .lines()
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .collect();
    let mut groups = std::collections::BTreeMap::new();
    for r in rows {
        groups
            .entry((r[0], r[1].parse::<u32>().unwrap()))
            .or_insert_with(Vec::new)
            .push(r);
    }
    println!("family,bits,op,library,batch,operations,elapsed_ns,ns_per_op");
    for ((kind, k), rs) in groups {
        assert_eq!(rs.len(), LEN);
        for (i, r) in rs.iter().enumerate() {
            let a = CString::new(r[2]).unwrap();
            let b = CString::new(r[3]).unwrap();
            // SAFETY: i < LEN and both strings live until the inputs have been copied.
            unsafe { set_input(i as i32, a.as_ptr(), b.as_ptr()) }
        }
        if kind == "gcd" {
            let x = parse::<BigUint>(&rs, true);
            let y = parse::<Natural>(&rs, true);
            let want: Vec<_> = rs.iter().map(|r| r[4]).collect();
            for (i, expected) in want.iter().enumerate() {
                let s = CString::new(*expected).unwrap();
                // SAFETY: the current group has LEN initialized inputs, s lives through the call.
                unsafe { check_gcd(i as i32, s.as_ptr()) }
            }
            let mut tasks = vec![];
            for (name, which) in [("GMP", 0), ("FLINT", 1)] {
                // SAFETY: single-threaded access to the initialized C arrays.
                add(&mut tasks, name, move |n| unsafe {
                    run_gcd(which, n as i32)
                });
            }
            rust(&mut tasks, "Malachite", &y, &want, |a, b| a.gcd(b));
            rust(&mut tasks, "Malachite-roundtrip", &x, &want, backend::gcd);
            rust(&mut tasks, "Lehmer", &x, &want, lehmer::gcd);
            rust(&mut tasks, "Half", &x, &want, half::gcd);
            measure(kind, k, "gcd", tasks);
            continue;
        }
        let d = parse::<R>(&rs, true);
        let m = parse::<M>(&rs, true);
        let small = parse::<Rational32>(&rs, k <= 14);
        let mid = parse::<Rational64>(&rs, k <= 30);
        let large = parse::<Rational128>(&rs, k <= 60);
        let wide = parse::<Rational256>(&rs, k <= 120);
        let ops: &[usize] = match kind {
            "independent" => &[0, 1, 2, 3],
            name if name.starts_with("independent-seed-") => &[0, 1],
            "common" => &[0, 2],
            "inverse" => &[2],
            "identical" => &[2, 3],
            _ => unreachable!(),
        };
        for &op in ops {
            let want: Vec<_> = rs.iter().map(|r| r[op + 4]).collect();
            let mut tasks = vec![];
            for (i, expected) in want.iter().enumerate() {
                let s = CString::new(*expected).unwrap();
                // SAFETY: inputs initialized, i < LEN and s is borrowed only during this call.
                unsafe { check_c(i as i32, op as i32, s.as_ptr()) }
            }
            for (name, lib, fresh) in [
                ("GMP", 0, 0),
                ("FLINT", 1, 0),
                ("GMP-new", 0, 1),
                ("FLINT-new", 1, 1),
            ] {
                // SAFETY: single-threaded access to initialized C arrays, op in 0..4.
                add(&mut tasks, name, move |count| unsafe {
                    run_c(lib, op as i32, count as i32, fresh)
                });
            }
            macro_rules! normal {
                ($label:literal,$inputs:ident) => {
                    match op {
                        0 => rust(&mut tasks, $label, &$inputs, &want, |x, y| x + y),
                        1 => rust(&mut tasks, $label, &$inputs, &want, |x, y| x - y),
                        2 => rust(&mut tasks, $label, &$inputs, &want, |x, y| x * y),
                        _ => rust(&mut tasks, $label, &$inputs, &want, |x, y| x / y),
                    }
                };
            }
            normal!("Malachite", m);
            match op {
                0 => rust(&mut tasks, "numkit", &d, &want, |x, y| x + y),
                1 => rust(&mut tasks, "numkit", &d, &want, |x, y| x - y),
                2 => rust(&mut tasks, "numkit", &d, &want, |x, y| x * y),
                _ => rust(&mut tasks, "numkit", &d, &want, |x, y| {
                    x.checked_div(y).unwrap()
                }),
            }
            macro_rules! bounded {
                ($label:literal,$inputs:ident) => {
                    match op {
                        0 => rust(&mut tasks, $label, &$inputs, &want, |x, y| {
                            x.checked_add(*y).unwrap()
                        }),
                        1 => rust(&mut tasks, $label, &$inputs, &want, |x, y| {
                            x.checked_sub(*y).unwrap()
                        }),
                        2 => rust(&mut tasks, $label, &$inputs, &want, |x, y| {
                            x.checked_mul(*y).unwrap()
                        }),
                        _ => rust(&mut tasks, $label, &$inputs, &want, |x, y| {
                            x.checked_div(*y).unwrap()
                        }),
                    }
                };
            }
            bounded!("Rational32", small);
            bounded!("Rational64", mid);
            bounded!("Rational128", large);
            bounded!("Rational256", wide);
            measure(kind, k, ["add", "sub", "mul", "div"][op], tasks);
        }
    }
    unsafe {
        // SAFETY: all tasks have finished and each C object is cleared once.
        cleanup();
    }
}
