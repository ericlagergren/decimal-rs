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
    if name in ('extend', 'convert', 'combined'):
        a=change(a, '/// Zero-extend', '/// Narrow a significand', """/// Zero-extend a coefficient.
pub(crate) const fn extend<const B: usize, const L: usize>(x: ruint::Uint<B, L>) -> Int {
    const { assert!(L <= 16) };
    Int::from_limbs_slice(x.as_limbs())
}

""")
    if name in ('word', 'convert', 'combined'):
        a=change(a, '    let mut a = [0; 16];\n    a[0] = n;', '/// Compare magnitudes', """    Int::from_limbs_slice(&[n])
}

""")
    if name in ('power','combined'):
        e=change(e, '/// A product of two 512-bit factors', '/// Handle exact powers',
                 (HERE / 'exact.rs').read_text()+'\n')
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
        main(Path(tmp), ['base'] + (sys.argv[1:] or ['extend','word','convert','power','combined']))
