"""Measure complete bounded decimal calls with alternative tail division kernels."""
from pathlib import Path
import random
import shutil
import statistics as stats
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
ARITH = Path('src/elementary/arith.rs')
GAUSS = Path('src/elementary/gaussian.rs')
INHERENT = Path('src/inherent.rs')
N = 20


def change(src, start, end, text):
    i = src.index(start)
    return src[:i] + text + src[src.index(end, i):]


def variant(name):
    a,g,h = ((ROOT/f).read_text() for f in (ARITH,GAUSS,INHERENT))
    if name in ('ruint', 'compact'):
        # These release examples do not use const call sites. Relax the
        # signature in the temporary copy only to time non-const division.
        for fn in ('erf(', 'erfc(', 'tail(', 'gaussian('):
            g = g.replace('const fn '+fn, 'fn '+fn)
        h = change(h,'macro_rules! special {','/// Inherent entry points',
                   h[h.index('macro_rules! special {'):h.index('/// Inherent entry points')].replace('pub const fn','pub fn'))
        a = a.replace('const fn tail_quotient','fn tail_quotient')
        a = a.replace('    divide_words(x, y, 14, 7).0', '''    x.wrapping_div(y)''' if name=='ruint' else '''    type U896 = ruint::Uint<896, 14>;
    Int::from(U896::from(x).wrapping_div(U896::from(y)))''')
    if name in ('skip','recip','biased'):
        a=a.replace('divide_words(x, y, 14, 7)', 'divide_words::<true>(x, y, 14, 7)').replace(
            'divide_words(x, y, x.bit_len()', 'divide_words::<false>(x, y, x.bit_len()').replace(
            'const fn divide_words(', 'const fn divide_words<const TAIL: bool>(').replace(
            'let mut j = m - n + 1;', 'let mut j = if TAIL { 7 } else { m - n + 1 };')
    if name in ('recip','biased'):
        a=a.replace('    let mut j = if TAIL', '''    let inv = if TAIL { (u128::MAX / d) as u64 } else { 0 };
    let mut j = if TAIL''').replace('''        } else {
            top / d''', '''        } else if TAIL {
            let high = top >> 64;
            let low = top as u64 as u128;
            let q = high + ((high * inv as u128 + low) >> 64);
            let rem = top - q*d;
            q + (rem >= d) as u128 + (rem >= 2*d) as u128
        } else {
            top / d''')
        if name == 'biased':
            a=a.replace('high * inv as u128 + low','high * (inv as u128 + 1) + low').replace(
                'let rem = top - q*d;\n            q + (rem >= d) as u128 + (rem >= 2*d) as u128',
                'let p = q*d;\n            q + (top >= p + d) as u128 - (top < p) as u128')
    return a,g,h


def capture(path):
    return subprocess.check_output([str(path)], text=True).splitlines()


def main(tmp):
    variants=['base','skip','recip','biased','ruint','compact']
    work = tmp / 'work'
    shutil.copytree(ROOT, work, ignore=shutil.ignore_patterns('.git','target'))
    shutil.copyfile(HERE/'calls.rs',work/'examples/gaussian_time.rs')
    for name in variants:
        for f,src in zip((ARITH,GAUSS,INHERENT),variant(name)):
            (work/f).write_text(src)
        subprocess.run(['cargo','build','--release','--locked','--no-default-features','--example','gaussian_time'], cwd=work, check=True)
        shutil.copy2(work/'target/release/examples/gaussian_time',tmp/name)
        print('built',name, (tmp/name).stat().st_size, flush=True)
    samples={}
    expected={}
    rng=random.Random(211)
    for i in range(N+2):
        if i%2==0:
            order=variants.copy()
            rng.shuffle(order)
        else:
            order.reverse()
        for name in order:
            for line in capture(tmp/name):
                k,ns,value=line.split(' ',2)
                assert expected.setdefault(k,value)==value,(name,k,value,expected[k])
                if i>=2:
                    samples.setdefault((name,k),[]).append(float(ns))
    print('case baseline_ns candidate_ns paired_ratio central_low central_high')
    for name in variants[1:]:
        results={}
        for k in expected:
            a,b=samples['base',k],samples[name,k]
            ratios=sorted(y/x for x,y in zip(a,b))
            assert len(ratios)==N
            print(f'{name}/{k} {stats.median(a):.3f} {stats.median(b):.3f} '
                  f'{stats.median(ratios):.4f} {ratios[4]:.4f} {ratios[-5]:.4f}')
            _,op,s=k.split('/')
            x=float(s)
            if 8<=abs(x)<(100000 if op=='try_erfc' and x>0 else 18):
                results[k]=stats.median(ratios)
        print('summary',name,len(results),round(stats.geometric_mean(results.values()),4),
              round(min(results.values()),4),round(max(results.values()),4))


if __name__=='__main__':
    subprocess.run(['rustc','-Vv'],check=True)
    with tempfile.TemporaryDirectory() as tmp:
        main(Path(tmp))
