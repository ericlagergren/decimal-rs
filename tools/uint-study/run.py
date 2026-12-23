"""Compare private kernels and public decimal calls on one native host."""
import collections
from pathlib import Path
import random
import shutil
import statistics as stats
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
ARITH = Path('src/elementary/arith.rs')
ELEM = Path('src/elementary.rs')
N = 20


def change(src, start, end, text):
    i = src.index(start)
    return src[:i] + text + src[src.index(end, i):]


def variant(name):
    a = (ROOT / ARITH).read_text()
    e = (ROOT / ELEM).read_text()
    if name in ('limbs', 'both', 'all', 'select', 'prefix'):
        a = change(a, '/// Zero-extend', '/// Compare magnitudes', '''/// Zero-extend a coefficient.
pub(crate) const fn extend<const B: usize, const L: usize>(x: ruint::Uint<B, L>) -> Int {
    Int::from_limbs_slice(x.as_limbs())
}

/// Narrow a significand after restoring its scale.
pub(crate) const fn narrow(x: Int) -> Wide {
    debug_assert!(x.bit_len() <= 512);
    Wide::wrapping_from_limbs_slice(x.as_limbs())
}

/// Single-limb integer.
pub(crate) const fn word(n: u64) -> Int {
    Int::from_limbs_slice(&[n])
}

''')
    if name in ('mul', 'both', 'all', 'select', 'prefix'):
        a = change(a, '/// Schoolbook', '/// Nonzero divisor', '''/// Product modulo 2^1024.
pub(crate) const fn product(a: Int, b: Int) -> Int {
    a.wrapping_mul(b)
}

''')
    if name in ('borrow', 'all'):
        a = change(a, '/// Compare magnitudes', '/// Product modulo' if name=='all' else '/// Schoolbook', '''/// Unsigned borrow.
pub(crate) const fn lt(a: Int, b: Int) -> bool {
    a.overflowing_sub(b).1
}

''')
    if name in ('checked', 'all'):
        e = e.replace('fn exact_power(m: Wide, mut n:', 'fn exact_power(m: Wide, n:')
        e = change(e, '    let mut factor = extend(m);', '/// Handle exact powers', '''    match m.checked_pow(Wide::from_limbs_slice(&[n as u64])) {
        Some(z) if lt(extend(z), ten(153)) => Some(z),
        _ => None,
    }
}

''')
    if name in ('hybrid','select','prefix'):
        e=e.replace('fn exact_power(m: Wide, mut n:', 'fn exact_power(m: Wide, n:')
        e=change(e,'    let mut factor = extend(m);', '/// Handle exact powers', """    if n == 0 {
        return Some(Wide::ONE);
    }
    if (m.bit_len().saturating_sub(1) as u64) * n as u64 >= 509 {
        return None;
    }
    if m.bit_len() <= 64 && m.as_limbs()[0].is_power_of_two() {
        return match m.checked_pow(Wide::from_limbs_slice(&[n as u64])) {
            Some(z) if lt(extend(z), ten(153)) => Some(z),
            _ => None,
        };
    }
    let mut z = m;
    let mut bit = n.ilog2();
    while bit > 0 {
        bit -= 1;
        let Some(square) = z.checked_mul(z) else { return None };
        z = square;
        if (n >> bit) & 1 != 0 {
            let Some(prod) = z.checked_mul(m) else { return None };
            z = prod;
        }
    }
    if lt(extend(z), ten(153)) { Some(z) } else { None }
}

""")
    if name == 'prefix':
        e=change(e,'    let mut z = m;\n    let mut bit = n.ilog2();', '/// Handle exact powers', """    let m = extend(m);
    let mut z = m;
    let mut bit = n.ilog2();
    while bit > 0 {
        bit -= 1;
        z = product(z,z);
        if z.bit_len() > 512 { return None; }
        if (n >> bit) & 1 != 0 {
            z = product(z,m);
            if z.bit_len() > 512 { return None; }
        }
    }
    if lt(z, ten(153)) { Some(narrow(z)) } else { None }
}

""")
    if name == 'normalize':
        a = change(a, '    let mut u = [0u64; 17];', '    let d = v[n - 1]', """    let mut u = ruint::Uint::<1088, 17>::from_limbs_slice(x.as_limbs())
        .wrapping_shl(shift)
        .into_limbs();
    let mut i;
""")
        a = change(a, '    let mut rem = [0; 16];', '/// Integer quotient', """    let rem = Int::from_limbs_slice(u.split_at(n).0);
    (Int::from_limbs(q), rem.wrapping_shr(shift))
}

""")
    if name == 'all':
        a = change(a, '/// Exponentiation by squaring', '/// Newton iteration', '''/// Integer exponentiation.
pub(crate) const fn power(x: Int, n: u32) -> Int {
    x.wrapping_pow(word(n as u64))
}

''')
    return a, e


def output(path):
    return subprocess.check_output([str(path)], text=True).splitlines()


def report(name, pairs):
    a, b = zip(*pairs)
    ratios = sorted(y/x for x, y in pairs)
    assert len(ratios) == N
    print(f'{name} {stats.median(a):.3f} {stats.median(b):.3f} '
          f'{stats.median(ratios):.4f} {ratios[4]:.4f} {ratios[-5]:.4f}')


def main(tmp, variants):
    print('host', subprocess.check_output(['rustc','-Vv'],text=True), flush=True)
    work = tmp / 'work'
    shutil.copytree(ROOT, work, ignore=shutil.ignore_patterns('.git','target'))
    for which in ('kernels', 'public'):
        shutil.copyfile(HERE / (which+'.rs'), work / 'examples' / ('uint_'+which+'.rs'))
    for name in variants:
        a, e = variant(name)
        (work / ARITH).write_text(a)
        (work / ELEM).write_text(e)
        cmd = ['cargo','build','--release','--locked','--no-default-features','--example','uint_public']
        if name == 'base':
            cmd.extend(['--example','uint_kernels'])
        subprocess.run(cmd, cwd=work, check=True)
        bins = work / 'target/release/examples'
        shutil.copy2(bins / 'uint_public', tmp / name)
        print('built',name, (tmp/name).stat().st_size, flush=True)
    print('case baseline_ns candidate_ns paired_ratio central_low central_high')
    kernels = collections.defaultdict(list)
    for line in output(work / 'target/release/examples/uint_kernels'):
        k, x, y = line.split()
        kernels[k].append((float(x),float(y)))
    for k, v in kernels.items():
        report('kernel/'+k, v)
    samples = collections.defaultdict(list)
    expected = {}
    rng = random.Random(4351)
    for i in range(N+2):
        if i%2 == 0:
            order = variants.copy()
            rng.shuffle(order)
        else:
            order.reverse()
        for name in order:
            for line in output(tmp/name):
                key, ns, value = line.split(' ',2)
                assert expected.setdefault(key, value) == value, (name,key,value)
                if i>=2:
                    samples[name,key].append(float(ns))
    for name in variants[1:]:
        ratios=[]
        for key in expected:
            x,y = samples['base',key],samples[name,key]
            report(name+'/'+key,list(zip(x,y)))
            ratios.append(stats.median(b/a for a,b in zip(x,y)))
        print('summary',name,len(ratios),round(stats.geometric_mean(ratios),4),
              round(min(ratios),4),round(max(ratios),4))


if __name__=='__main__':
    with tempfile.TemporaryDirectory() as tmp:
        main(Path(tmp), ['base'] + (sys.argv[1:] or ['limbs','mul','both','borrow','checked','normalize','all','hybrid','select','prefix']))
