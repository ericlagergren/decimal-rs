//! Compare Rust decimal crates on matching operand sets.
//!
//! The check command emits results for judge.py. The bench command times
//! shuffled workloads for report.py. Interpret each group using its scale,
//! rounding rule and overflow behavior as described in the package README.
use std::{
    cell::RefCell,
    fmt::{Display, Write},
    hint::black_box,
    rc::Rc,
    time::Instant,
};

use numkit::{
    Bid32, Bid64, Bid128, Compact64, DotNetDecimal, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256,
    Numeric, Rounding, Rounding::HalfUp, Scaled128,
};
use decimal_scaled::{D18, D38, D76, RoundingMode::HalfAwayFromZero as AWAY};
use fixed_num::{
    Dec19x19,
    ops::{CheckedAdd, CheckedDiv, CheckedMul},
};
use primitive_fixed_point_decimal::ConstScaleFpdec as P;
use rust_decimal::Decimal as RD;

type M = (i128, u32);
type Pairs = Vec<(M, M)>;
const N: usize = 8192;

struct R(u64);
impl R {
    fn n(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn b(&mut self, k: u64) -> u64 {
        self.n() % k
    }
    /// A coefficient of exactly d digits.
    fn digits(&mut self, d: u32) -> i128 {
        let lo = 10i128.pow(d - 1);
        let w = ((self.n() as u128) << 64 | self.n() as u128) >> 1;
        lo + (w % (9 * lo) as u128) as i128
    }
    fn len(&mut self, (a, b): (u32, u32)) -> i128 {
        let d = a + self.b((b - a + 1) as u64) as u32;
        self.digits(d)
    }
}
/// Digit ranges and scales for each operand. `keep` rejects pairs whose result cannot fit.
fn gen_(
    seed: u64,
    a: (u32, u32),
    b: (u32, u32),
    s: impl Fn(&mut R) -> (u32, u32),
    signs: bool,
    keep: impl Fn(i128, i128) -> bool,
) -> Rc<Pairs> {
    let mut r = R(seed);
    let mut v = Vec::with_capacity(N);
    while v.len() < N {
        let (mut x, mut y) = (r.len(a), r.len(b));
        if !keep(x, y) {
            continue;
        }
        if signs {
            if r.b(2) == 0 {
                x = -x
            }
            if r.b(2) == 0 {
                y = -y
            }
        }
        let (p, q) = s(&mut r);
        v.push(((x, p), (y, q)));
    }
    Rc::new(v)
}
struct E {
    g: &'static str,
    op: &'static str,
    w: &'static str,
    lib: &'static str,
    run: Box<dyn Fn()>,
    show: Box<dyn Fn(usize) -> String>,
}
fn txt(m: M) -> String {
    let s = format!("{:0w$}", m.0.unsigned_abs(), w = m.1 as usize + 1);
    let (i, f) = s.split_at(s.len() - m.1 as usize);
    format!(
        "{}{i}{}{f}",
        if m.0 < 0 { "-" } else { "" },
        if m.1 > 0 { "." } else { "" }
    )
}

macro_rules! opt {
    ($e:expr) => {
        match $e {
            Some(x) => x.to_string(),
            None => "none".into(),
        }
    };
}
macro_rules! res {
    ($e:expr) => {
        match $e {
            Ok(x) => x.to_string(),
            Err(_) => "none".into(),
        }
    };
}

fn bin<T: Copy + 'static, U: 'static>(
    es: &mut Vec<E>,
    g: &'static str,
    op: &'static str,
    w: &'static str,
    lib: &'static str,
    p: &Rc<Pairs>,
    mk: impl Fn(M) -> T,
    f: impl Fn(T, T) -> U + Copy + 'static,
    sh: impl Fn(U) -> String + 'static,
) {
    let v: Rc<Vec<(T, T)>> = Rc::new(p.iter().map(|&(a, b)| (mk(a), mk(b))).collect());
    let (v2, p2) = (v.clone(), p.clone());
    es.push(E {
        g,
        op,
        w,
        lib,
        run: Box::new(move || {
            for &(a, b) in v.iter() {
                black_box(f(black_box(a), black_box(b)));
            }
        }),
        show: Box::new(move |i| {
            let (a, b) = v2[i];
            format!("{}\t{}\t{}", txt(p2[i].0), txt(p2[i].1), sh(f(a, b)))
        }),
    });
}
fn un<T: Copy + 'static, U: 'static>(
    es: &mut Vec<E>,
    g: &'static str,
    op: &'static str,
    w: &'static str,
    lib: &'static str,
    p: &Rc<Pairs>,
    mk: impl Fn(M) -> T,
    f: impl Fn(T) -> U + Copy + 'static,
    sh: impl Fn(U) -> String + 'static,
) {
    let v: Rc<Vec<T>> = Rc::new(p.iter().map(|&(a, _)| mk(a)).collect());
    let (v2, p2) = (v.clone(), p.clone());
    es.push(E {
        g,
        op,
        w,
        lib,
        run: Box::new(move || {
            for &a in v.iter() {
                black_box(f(black_box(a)));
            }
        }),
        show: Box::new(move |i| format!("{}\t-\t{}", txt(p2[i].0), sh(f(v2[i])))),
    });
}
fn text<T: Copy + Display + std::str::FromStr + 'static>(
    es: &mut Vec<E>,
    g: &'static str,
    w: &'static str,
    lib: &'static str,
    p: &Rc<Pairs>,
    mk: impl Fn(M) -> T,
) {
    let s: Rc<Vec<String>> = Rc::new(p.iter().map(|&(a, _)| txt(a)).collect());
    let s2 = s.clone();
    es.push(E {
        g,
        op: "parse",
        w,
        lib,
        run: Box::new(move || {
            for x in s.iter() {
                black_box(&black_box(x.as_str()).parse::<T>().ok());
            }
        }),
        show: Box::new(move |i| {
            format!("{}\t-\t{}", s2[i], res!(s2[i].parse::<T>().map_err(|_| ())))
        }),
    });
    let v: Rc<Vec<T>> = Rc::new(p.iter().map(|&(a, _)| mk(a)).collect());
    let (v2, p2) = (v.clone(), p.clone());
    let buf = RefCell::new(String::with_capacity(256));
    es.push(E {
        g,
        op: "format",
        w,
        lib,
        run: Box::new(move || {
            let mut b = buf.borrow_mut();
            for x in v.iter() {
                b.clear();
                let _ = write!(b, "{}", black_box(*x));
                black_box(b.as_str());
            }
        }),
        show: Box::new(move |i| format!("{}\t-\t{}", txt(p2[i].0), v2[i])),
    });
}
fn i<const K: usize>(x: i128) -> decimal_scaled::Int<K> {
    match x.try_into() {
        Ok(x) => x,
        Err(_) => panic!("{x}"),
    }
}
fn f256<const S: i16>(m: M) -> Fixed256<S> {
    let s = if m.0 < 0 { !0 } else { 0 };
    Fixed256::from_raw([m.0 as u64, (m.0 >> 64) as u64, s, s])
}

fn all() -> Vec<E> {
    let mut es = Vec::new();
    let e = &mut es;
    // Fixed scale. Every operand carries the type's scale.
    macro_rules! fixed { ($g:literal, $w:literal, $s:literal, $add:expr, $mul:expr, $div:expr; $($lib:literal, $mk:expr, $a:expr, $m:expr, $d:expr, $sh:expr;)*) => {{
        let (pa, pm, pd) = ($add, $mul, $div);
        $( bin(e, $g, "add", $w, $lib, &pa, $mk, $a, $sh); bin(e, $g, "mul", $w, $lib, &pm, $mk, $m, $sh); bin(e, $g, "div", $w, $lib, &pd, $mk, $d, $sh); )*
    }}}
    let at = |s: u32| move |_: &mut R| (s, s);
    let f = |x: i128| x as f64;
    // 32-bit, scale 4
    let t = gen_(1, (4, 7), (4, 7), at(4), true, move |a, b| {
        f(a) * f(b) < 1e13
    });
    let d = gen_(2, (5, 9), (4, 7), at(4), true, move |a, b| {
        f(a) / f(b) < 1e5 && a < 1 << 30
    });
    fixed!("fixed32 s4", "any", 4, t.clone(), t.clone(), d;
        "numkit Fixed32", |m: M| Fixed32::<4>::from_raw(m.0 as i32), |a, b| a.checked_add(b), |a, b| a.checked_mul(b, HalfUp), |a, b| a.checked_div(b, HalfUp), |r| res!(r);
        "primitive_fpdec i32", |m: M| P::<i32, 4>::from_mantissa(m.0 as i32), |a, b| a.checked_add(b), |a, b| a.checked_mul::<i32, 4, 4>(b), |a, b| a.checked_div::<i32, 4, 4>(b), |r| opt!(r););
    macro_rules! f64s { ($g:literal, $w:literal, $s:literal, $t:expr, $d:expr) => {{ let (t, d) = ($t, $d);
        fixed!($g, $w, $s, t.clone(), t.clone(), d.clone();
        "numkit Fixed64", |m: M| Fixed64::<$s>::from_raw(m.0 as i64), |a, b| a.checked_add(b), |a, b| a.checked_mul(b, HalfUp), |a, b| a.checked_div(b, HalfUp), |r| res!(r);
        "primitive_fpdec i64", |m: M| P::<i64, $s>::from_mantissa(m.0 as i64), |a, b| a.checked_add(b), |a, b| a.checked_mul::<i64, $s, $s>(b), |a, b| a.checked_div::<i64, $s, $s>(b), |r| opt!(r);
        "decimal-scaled D18", |m: M| D18::<$s>::from_bits(i(m.0)), |a, b| a.checked_add(b), |a, b| Some(a.mul_with(b, AWAY)), |a, b| Some(a.div_with(b, AWAY)), |r| opt!(r););
        text(e, $g, $w, "numkit Fixed64", &t, |m| Fixed64::<$s>::from_raw(m.0 as i64));
        text(e, $g, $w, "primitive_fpdec i64", &t, |m| P::<i64, $s>::from_mantissa(m.0 as i64));
        text(e, $g, $w, "decimal-scaled D18", &t, |m| D18::<$s>::from_bits(i(m.0)));
    }}}
    f64s!(
        "fixed64 s2",
        "short",
        2,
        gen_(3, (3, 7), (3, 7), at(2), false, |_, _| true),
        gen_(4, (3, 7), (3, 7), at(2), false, |_, _| true)
    );
    f64s!(
        "fixed64 s8",
        "wide",
        8,
        gen_(5, (10, 13), (10, 13), at(8), true, |_, _| true),
        gen_(6, (14, 18), (9, 13), at(8), true, move |a, b| f(a) / f(b)
            < 4e10)
    );
    macro_rules! f128s { ($g:literal, $w:literal, $t:expr, $d:expr) => {{ let (t, d) = ($t, $d);
        fixed!($g, $w, 19, t.clone(), t.clone(), d.clone();
        "numkit Fixed128", |m: M| Fixed128::<19>::from_raw(m.0), |a, b| a.checked_add(b), |a, b| a.checked_mul(b, HalfUp), |a, b| a.checked_div(b, HalfUp), |r| res!(r);
        "primitive_fpdec i128", |m: M| P::<i128, 19>::from_mantissa(m.0), |a, b| a.checked_add(b), |a, b| a.checked_mul::<i128, 19, 19>(b), |a, b| a.checked_div::<i128, 19, 19>(b), |r| opt!(r);
        "decimal-scaled D38", |m: M| D38::<19>::from_bits(i(m.0)), |a, b| a.checked_add(b), |a, b| Some(a.mul_with(b, AWAY)), |a, b| Some(a.div_with(b, AWAY)), |r| opt!(r);
        "fixed-num Dec19x19", |m: M| Dec19x19::from_repr(m.0), |a, b| CheckedAdd::checked_add(a, b), |a, b| CheckedMul::checked_mul(a, b), |a, b| CheckedDiv::checked_div(a, b), |r| opt!(r););
        text(e, $g, $w, "numkit Fixed128", &t, |m| Fixed128::<19>::from_raw(m.0));
        text(e, $g, $w, "primitive_fpdec i128", &t, |m| P::<i128, 19>::from_mantissa(m.0));
        text(e, $g, $w, "decimal-scaled D38", &t, |m| D38::<19>::from_bits(i(m.0)));
        text(e, $g, $w, "fixed-num Dec19x19", &t, |m| Dec19x19::from_repr(m.0));
    }}}
    let up = |v: Rc<Pairs>| {
        Rc::new(
            v.iter()
                .map(|&(a, b)| ((a.0 * 10i128.pow(17), 19), (b.0 * 10i128.pow(17), 19)))
                .collect::<Pairs>(),
        )
    };
    f128s!(
        "fixed128 s19",
        "short",
        up(gen_(7, (3, 7), (3, 7), at(2), false, |_, _| true)),
        up(gen_(8, (3, 7), (3, 7), at(2), false, |_, _| true))
    );
    f128s!(
        "fixed128 s19",
        "wide",
        gen_(9, (22, 28), (22, 28), at(19), true, |_, _| true),
        gen_(10, (28, 37), (19, 27), at(19), true, move |a, b| f(a)
            / f(b)
            < 1e18)
    );
    macro_rules! small128 { ($t:expr, $d:expr) => {{ let (t, d) = ($t, $d); fixed!("fixed128 s2", "short", 2, t.clone(), t.clone(), d.clone();
        "numkit Fixed128", |m: M| Fixed128::<2>::from_raw(m.0), |a, b| a.checked_add(b), |a, b| a.checked_mul(b, HalfUp), |a, b| a.checked_div(b, HalfUp), |r| res!(r);
        "primitive_fpdec i128", |m: M| P::<i128, 2>::from_mantissa(m.0), |a, b| a.checked_add(b), |a, b| a.checked_mul::<i128, 2, 2>(b), |a, b| a.checked_div::<i128, 2, 2>(b), |r| opt!(r);
        "decimal-scaled D38", |m: M| D38::<2>::from_bits(i(m.0)), |a, b| a.checked_add(b), |a, b| Some(a.mul_with(b, AWAY)), |a, b| Some(a.div_with(b, AWAY)), |r| opt!(r);); }}}
    small128!(
        gen_(50, (3, 7), (3, 7), at(2), false, |_, _| true),
        gen_(51, (3, 7), (3, 7), at(2), false, |_, _| true)
    );
    macro_rules! f256s { ($w:literal, $t:expr, $d:expr) => { fixed!("fixed256 s18", $w, 18, $t, $t, $d;
        "numkit Fixed256", f256::<18>, |a, b| a.checked_add(b), |a, b| a.checked_mul(b, HalfUp), |a, b| a.checked_div(b, HalfUp), |r| res!(r);
        "decimal-scaled D76", |m: M| D76::<18>::from_bits(i(m.0)), |a, b| a.checked_add(b), |a, b| Some(a.mul_with(b, AWAY)), |a, b| Some(a.div_with(b, AWAY)), |r| opt!(r);) }}
    f256s!(
        "wide",
        gen_(11, (28, 37), (28, 37), at(18), true, |_, _| true),
        gen_(12, (28, 37), (19, 30), at(18), true, |_, _| true)
    );

    macro_rules! num { ($g:literal, $w:literal, $p:literal, $s:literal, $t:expr, $d:expr) => { fixed!($g, $w, $s, $t, $t, $d;
        "numkit Numeric", |m: M| Numeric::<$p, $s>::from_i128(m.0).unwrap(), |a, b| a.checked_add(b), |a, b| a.checked_mul(b, HalfUp), |a, b| a.checked_div(b, HalfUp), |r| res!(r);) }}
    num!(
        "numeric 9,4",
        "any",
        9,
        4,
        gen_(1, (4, 7), (4, 7), at(4), true, move |a, b| f(a) * f(b)
            < 1e13),
        gen_(2, (5, 9), (4, 7), at(4), true, move |a, b| f(a) / f(b)
            < 9e4
            && a < 1 << 30)
    );
    num!(
        "numeric 18,2",
        "short",
        18,
        2,
        gen_(3, (3, 7), (3, 7), at(2), false, |_, _| true),
        gen_(4, (3, 7), (3, 7), at(2), false, |_, _| true)
    );
    num!(
        "numeric 38,19",
        "wide",
        38,
        19,
        gen_(9, (22, 28), (22, 28), at(19), true, |_, _| true),
        gen_(10, (28, 37), (19, 27), at(19), true, move |a, b| f(a)
            / f(b)
            < 1e18)
    );
    num!(
        "numeric 76,18",
        "wide",
        76,
        18,
        gen_(11, (28, 37), (28, 37), at(18), true, |_, _| true),
        gen_(12, (28, 37), (19, 30), at(18), true, |_, _| true)
    );
    {
        let (t, d) = (
            gen_(60, (15, 20), (12, 17), at(9), true, |_, _| true),
            gen_(61, (18, 28), (10, 18), at(9), true, move |a, b| {
                f(a) / f(b) < 1e18
            }),
        );
        fixed!("fixed96 s9", "wide", 9, t.clone(), t, d; "numkit Fixed96", |m: M| Fixed96::<9>::from_raw(m.0).unwrap(), |a, b| a.checked_add(b), |a, b| a.checked_mul(b, HalfUp), |a, b| a.checked_div(b, HalfUp), |r| res!(r););
    }
    // Scale stored with each value.
    macro_rules! float { ($g:literal, $w:literal, $add:expr, $mul:expr, $div:expr; $($lib:literal, $mk:expr, $a:expr, $m:expr, $d:expr, $sh:expr;)*) => {{
        let (pa, pm, pd) = ($add, $mul, $div);
        $( bin(e, $g, "add", $w, $lib, &pa, $mk, $a, $sh); bin(e, $g, "mul", $w, $lib, &pm, $mk, $m, $sh); bin(e, $g, "div", $w, $lib, &pd, $mk, $d, $sh);
           bin(e, $g, "cmp", $w, $lib, &pa, $mk, |a, b| a.partial_cmp(&b), |r| format!("{r:?}")); text(e, $g, $w, $lib, &pa, $mk); )*
    }}}
    macro_rules! all128 { ($w:literal, $t:expr, $d:expr) => {{ let (t, d) = ($t, $d); float!("scale/value 128", $w, t.clone(), t.clone(), d.clone();
        "decimax Dec128", |m: M| decimax::Dec128::from_parts(m.0, m.1), |a, b| a.checked_add(b), |a, b| a.checked_mul(b), |a, b| a.checked_div(b), |r| opt!(r);
        "rust_decimal", |m: M| RD::from_i128_with_scale(m.0, m.1), |a, b| a.checked_add(b), |a, b| a.checked_mul(b), |a, b| a.checked_div(b), |r| opt!(r);
        "numkit DotNetDecimal", |m: M| DotNetDecimal::new(m.0 < 0, m.0.unsigned_abs(), m.1 as u8).unwrap(), |a, b| a.checked_add(b), |a, b| a.checked_mul(b), |a, b| a.checked_div(b), |r| res!(r);
        "numkit Scaled128", |m: M| Scaled128::new(m.0, m.1 as i32), |a, b| a.checked_add(b), |a, b| a.checked_mul(b, Rounding::HalfEven), |a, b| a.checked_div(b, Rounding::HalfEven), |r| res!(r);
        "numkit Bid128", |m: M| txt(m).parse::<Bid128>().unwrap(), |a, b| a + b, |a, b| a * b, |a, b| a / b, |r| r.to_string();) }}}
    macro_rules! all64 { ($w:literal, $t:expr, $d:expr) => {{ let (t, d) = ($t, $d); float!("scale/value 64", $w, t.clone(), t.clone(), d.clone();
        "decimax Dec64", |m: M| decimax::Dec64::from_parts(m.0 as i64, m.1), |a, b| a.checked_add(b), |a, b| a.checked_mul(b), |a, b| a.checked_div(b), |r| opt!(r);
        "numkit Compact64", |m: M| Compact64::new(m.0, m.1 as i32).unwrap(), |a, b| a.checked_add(b), |a, b| a.checked_mul(b, Rounding::HalfEven), |a, b| a.checked_div(b, Rounding::HalfEven), |r| res!(r);
        "numkit Bid64", |m: M| txt(m).parse::<Bid64>().unwrap(), |a, b| a + b, |a, b| a * b, |a, b| a / b, |r| r.to_string();) }}}
    let short = |s| gen_(s, (3, 7), (3, 7), at(2), false, |_, _| true);
    let mix = |r: &mut R| (r.b(7) as u32, r.b(7) as u32);
    let mixed = |s| gen_(s, (3, 7), (3, 7), mix, true, |_, _| true);
    all128!("short", short(20), short(21));
    all128!("mixed", mixed(22), mixed(23));
    all128!(
        "wide",
        gen_(
            24,
            (28, 28),
            (28, 28),
            |r| (r.b(7) as u32 + 14, r.b(7) as u32 + 14),
            true,
            |a, b| a < 1 << 96 && b < 1 << 96 && a > 0
        ),
        gen_(
            25,
            (28, 28),
            (20, 28),
            |r| (r.b(7) as u32 + 14, r.b(7) as u32 + 14),
            true,
            |a, b| a < 1 << 96 && b < 1 << 96
        )
    );
    all64!("short", short(26), short(27));
    all64!("mixed", mixed(28), mixed(29));
    all64!(
        "wide",
        gen_(
            30,
            (16, 16),
            (16, 16),
            |r| (r.b(4) as u32 + 8, r.b(4) as u32 + 8),
            true,
            |a, b| a < 1 << 55 && b < 1 << 55
        ),
        gen_(
            31,
            (16, 16),
            (10, 16),
            |r| (r.b(4) as u32 + 8, r.b(4) as u32 + 8),
            true,
            |a, b| a < 1 << 55 && b < 1 << 55
        )
    );
    let s32 = gen_(
        32,
        (3, 7),
        (3, 7),
        |r| (r.b(4) as u32, r.b(4) as u32),
        true,
        |_, _| true,
    );
    float!("scale/value 32", "any", s32.clone(), s32.clone(), s32.clone();
        "decimax Dec32", |m: M| decimax::Dec32::from_parts(m.0 as i32, m.1), |a, b| a.checked_add(b), |a, b| a.checked_mul(b), |a, b| a.checked_div(b), |r| opt!(r);
        "numkit Bid32", |m: M| txt(m).parse::<Bid32>().unwrap(), |a, b| a + b, |a, b| a * b, |a, b| a / b, |r| r.to_string(););

    // Maths at 38 digits. Positive arguments from 0.001 to 40.
    let x = gen_(40, (17, 20), (17, 20), at(19), false, |a, _| {
        a > 0 && a < 400_000_000_000_000_000_000
    });
    macro_rules! maths { ($($n:literal, $c:expr, $d:expr;)*) => { $( un(e, "maths fixed128 s19", $n, "0.001-10", "numkit Fixed128", &x, |m| Fixed128::<19>::from_raw(m.0), $c, |r| res!(r));
        un(e, "maths fixed128 s19", $n, "0.001-10", "decimal-scaled D38", &x, |m| D38::<19>::from_bits(i(m.0)), $d, |r| r.to_string()); )* }}
    maths!("exp", |a| a.try_exp(), |a| a.exp_strict(); "ln", |a| a.try_ln(), |a| a.ln_strict();
        "sin", |a| a.try_sin(), |a| a.sin_strict(); "sqrt", |a| a.try_sqrt_round(Rounding::HalfEven), |a| a.sqrt_strict(););
    es
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let es = all();
    if a[1] == "check" {
        let n: usize = a[2].parse().unwrap();
        for e in &es {
            for i in 0..n {
                println!("{}\t{}\t{}\t{}\t{}", e.g, e.op, e.w, e.lib, (e.show)(i));
            }
        }
        return;
    }
    let rounds: usize = a[2].parse().unwrap();
    let filter = a.get(3).cloned().unwrap_or_default();
    let mut r = R(a.get(4).map_or(99, |x| x.parse().unwrap()));
    let es: Vec<&E> = es
        .iter()
        .filter(|e| format!("{} {} {} {}", e.g, e.op, e.w, e.lib).contains(&filter))
        .collect();
    // Repeat each pass until it lasts about 1 ms.
    let reps: Vec<u32> = es
        .iter()
        .map(|e| {
            (e.run)();
            let t = Instant::now();
            (e.run)();
            (1_000_000 / t.elapsed().as_nanos().max(1) as u32).max(1)
        })
        .collect();
    for k in 0..rounds {
        let mut o: Vec<usize> = (0..es.len()).collect();
        for j in (1..o.len()).rev() {
            o.swap(j, r.b(j as u64 + 1) as usize);
        }
        for j in o {
            let e = es[j];
            (e.run)();
            let t = Instant::now();
            for _ in 0..reps[j] {
                (e.run)();
            }
            println!(
                "{}\t{}\t{}\t{}\t{k}\t{:.4}",
                e.g,
                e.op,
                e.w,
                e.lib,
                t.elapsed().as_nanos() as f64 / (reps[j] as f64 * N as f64)
            );
        }
    }
}
