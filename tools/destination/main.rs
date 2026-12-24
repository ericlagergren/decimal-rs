//! Standalone Rust driver. See README.md for build instructions.
#[cfg(not(any(baseline, plain)))]
use decimal::DecimalBuffer;
use decimal::{Context, Decimal};
use std::{
    ffi::{CStr, CString, c_char},
    hint::black_box,
    time::Instant,
};

const N: usize = 256;
const OPS: [&str; 7] = ["add", "sub", "mul", "div", "rem", "fma", "round"];

unsafe extern "C" {
    fn prepare();
    fn inputs(i: i32, a: *const c_char, b: *const c_char);
    fn precision(p: i32);
    fn reset_left();
    fn reference(op: i32, alias: i32, i: i32) -> *mut c_char;
    fn release_string(s: *mut c_char);
    fn run_mpd(op: i32, alias: i32) -> usize;
    fn finish();
}

// The counting binary is separate so allocator instrumentation cannot affect timings.
#[cfg(count)]
mod counting {
    use std::{
        alloc::{GlobalAlloc, Layout, System},
        sync::atomic::{AtomicUsize, Ordering::Relaxed},
    };
    struct Count;
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    #[global_allocator]
    static GLOBAL: Count = Count;
    // SAFETY: every request, pointer and layout is forwarded unchanged to System.
    unsafe impl GlobalAlloc for Count {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            CALLS.fetch_add(1, Relaxed);
            unsafe { System.alloc(l) }
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            unsafe { System.dealloc(p, l) }
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
            CALLS.fetch_add(1, Relaxed);
            unsafe { System.realloc(p, l, n) }
        }
    }
    pub fn take() -> usize {
        CALLS.swap(0, Relaxed)
    }
}

fn assign(op: i32, x: &mut Decimal, y: &Decimal) {
    match op {
        0 => *x += y,
        1 => *x -= y,
        2 => *x *= y,
        3 => *x /= y,
        4 => *x %= y,
        _ => unreachable!(),
    }
}

#[cfg(any(baseline, plain))]
type Output = Decimal;
#[cfg(not(any(baseline, plain)))]
type Output = DecimalBuffer;

#[cfg(not(baseline))]
fn dest<'a>(op: i32, c: &mut Context, d: &'a mut Output, x: &Decimal, y: &Decimal) -> &'a Decimal {
    match op {
        0 => c.add_into(d, x, y),
        1 => c.sub_into(d, x, y),
        2 => c.mul_into(d, x, y),
        3 => c.div_into(d, x, y),
        4 => c.rem_into(d, x, y),
        5 => c.fma_into(d, x, y, y),
        6 => c.round_into(d, x),
        _ => unreachable!(),
    }
}

#[cfg(baseline)]
fn dest<'a>(op: i32, c: &mut Context, d: &'a mut Output, x: &Decimal, y: &Decimal) -> &'a Decimal {
    *d = match op {
        0 => c.add(x, y),
        1 => c.sub(x, y),
        2 => c.mul(x, y),
        3 => c.div(x, y),
        4 => c.rem(x, y),
        5 => c.fma(x, y, y),
        6 => c.round(x),
        _ => unreachable!(),
    };
    d
}

fn bench(label: &str, width: usize, p: usize, op: i32, pairs: &[(Decimal, Decimal)]) {
    let alias = label.starts_with("assign");
    let mut cx = Context::new(p).unwrap();
    let mut output = Output::default();
    assert_eq!(pairs.len(), N);
    // SAFETY: the driver is single threaded. All C calls occur between prepare
    // and finish. Indices are in 0..N and C reads each string during the call.
    unsafe {
        precision(p as i32);
        for (i, (x, y)) in pairs.iter().enumerate() {
            let (a, b) = (
                CString::new(x.to_string()).unwrap(),
                CString::new(y.to_string()).unwrap(),
            );
            inputs(i as i32, a.as_ptr(), b.as_ptr());
        }
        reset_left();
        for (i, (x, y)) in pairs.iter().enumerate() {
            let s = reference(op, alias as i32, i as i32);
            assert!(!s.is_null());
            let expected = CStr::from_ptr(s)
                .to_str()
                .unwrap()
                .parse::<Decimal>()
                .unwrap();
            release_string(s);
            let mut v;
            let actual = if alias {
                v = x.clone();
                assign(op, &mut v, y);
                &v
            } else {
                dest(op, &mut cx, &mut output, x, y)
            };
            assert!(
                actual.total_cmp(&expected).is_eq(),
                "{label} {} {x} {y}: {actual} vs {expected}",
                OPS[op as usize]
            );
        }
    }
    let mut left: Vec<_> = Vec::with_capacity(N);
    for round in 0..if cfg!(count) { 1 } else { 8 } {
        for j in 0..2 {
            let rust = (round + j) % 2 == 0;
            let mut ns = 0;
            let mut batches = 0;
            let mut allocations = 0;
            loop {
                if alias {
                    if rust {
                        left.clear();
                        left.extend(pairs.iter().map(|(a, _)| a.clone()));
                    } else {
                        // SAFETY: input and alias arrays are initialized above.
                        unsafe { reset_left() };
                    }
                }
                #[cfg(count)]
                counting::take();
                let start = Instant::now();
                if rust {
                    if alias {
                        for (v, (_, b)) in left.iter_mut().zip(pairs) {
                            assign(op, v, black_box(b));
                            black_box(&*v);
                        }
                    } else {
                        for (a, b) in pairs {
                            black_box(dest(op, &mut cx, &mut output, black_box(a), black_box(b)));
                        }
                    }
                    #[cfg(count)]
                    {
                        allocations += counting::take();
                    }
                } else {
                    // SAFETY: one complete batch with the same op and inputs as reference.
                    allocations += unsafe { run_mpd(op, alias as i32) };
                }
                ns += start.elapsed().as_nanos();
                batches += 1;
                if cfg!(count) || ns >= 1_000_000 {
                    break;
                }
            }
            let value = if cfg!(count) {
                allocations as f64 / batches as f64
            } else {
                ns as f64 / (batches * N) as f64
            };
            println!(
                "{label},{width},{p},{},{},{round},{value:.4}",
                OPS[op as usize],
                if rust { "rust" } else { "mpdec" }
            );
        }
    }
}

/// Repeatable xorshift stream. Preserve the sequence of the earlier mixed
/// and five-place-gap addition controls even for cases we skip.
struct Generator(u64);
impl Generator {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn value(&mut self, n: usize, exp: Option<i32>) -> Decimal {
        let mut s = String::from(if self.next() % 2 == 0 { "" } else { "-" });
        s.push(char::from(b'1' + (self.next() % 9) as u8));
        for _ in 1..n {
            s.push(char::from(b'0' + (self.next() % 10) as u8));
        }
        let e = exp.unwrap_or_else(|| -((self.next() % 7) as i32));
        format!("{s}E{e}").parse().unwrap()
    }
}

fn main() {
    // SAFETY: single initialization for this process and no concurrent calls.
    unsafe { prepare() };
    println!(
        "case,digits,precision,op,library,round,{}",
        if cfg!(count) {
            "allocations_per_256"
        } else {
            "ns_per_op"
        }
    );
    let wide_only = std::env::var_os("WIDE_ONLY").is_some_and(|v| v == "1");
    let mut wide = Generator(152389);
    let mut mixed = Generator(72947);
    let mut controls = Generator(837833);
    for p in [16, 34, 100, 1000, 4096] {
        if p >= 34 {
            // Use the same signed p-digit integers for both assignments.
            let inputs: Vec<_> = (0..N)
                .map(|_| (wide.value(p, Some(0)), wide.value(p, Some(0))))
                .collect();
            bench("assign-wide", p, 10_000_000, 2, &inputs);
            bench("assign-wide", p, 16, 3, &inputs);
        }
        if wide_only {
            continue;
        }
        let pairs: Vec<_> = (0..N)
            .map(|_| (mixed.value(p, None), mixed.value(p, None)))
            .collect();
        if p <= 34 {
            for (case, a, b, gap, prec) in [
                ("equal", p, p, 0, p),
                ("exact", p, p, 5, p + 6),
                ("short", p / 2, p / 2, 1, p),
                ("tiny", p, 5, 2, p),
                ("distant", p, p, 35, p),
                ("unaligned", p, p + 5, 5, p),
            ] {
                let inputs: Vec<_> = (0..N)
                    .map(|_| (controls.value(a, Some(0)), controls.value(b, Some(-gap))))
                    .collect();
                if p == 34 && matches!(case, "exact" | "unaligned") {
                    bench(case, p, prec, 0, &inputs);
                }
            }
            if p == 16 {
                for _ in 0..N {
                    let _ = controls.value(5, Some(0));
                    let _ = controls.value(5, Some(0));
                }
                continue;
            }
        }
        for op in 0..7 {
            bench("context", p, if op == 6 { p - 5 } else { p }, op, &pairs);
        }
        for op in 0..5 {
            let v: Vec<_> = (0..N)
                .map(|i| {
                    let x = format!("8{}{:03}", "7".repeat(p - 4), i).parse().unwrap();
                    let y = match op {
                        2 => Decimal::from(3),
                        3 => Decimal::from(7),
                        _ => format!("5{}{:03}", "4".repeat(p - 4), i).parse().unwrap(),
                    };
                    (x, y)
                })
                .collect();
            bench("assign", p, if op == 3 { 16 } else { 10_000_000 }, op, &v);
            if op == 0 {
                for (case, y) in [
                    ("assign-unit", Decimal::ONE),
                    ("assign-grow", Decimal::new(1, 19)),
                ] {
                    let step: Vec<_> = v.iter().map(|(x, _)| (x.clone(), y.clone())).collect();
                    bench(case, p, 10_000_000, op, &step);
                }
            }
        }
    }
    // SAFETY: no C operations run after this point.
    unsafe { finish() };
}
