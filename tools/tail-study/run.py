"""Measure complete bounded decimal calls with alternative tail division kernels."""
from pathlib import Path
import random
import shutil
import statistics as stats
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
N = 20


def capture(path):
    return subprocess.check_output([str(path)], text=True).splitlines()


def main(tmp):
    variants=['base','adaptive','separate','quick']
    work = tmp / 'work'
    shutil.copytree(ROOT, work, ignore=shutil.ignore_patterns('.git','target'))
    shutil.copyfile(HERE/'calls.rs',work/'examples/gaussian_time.rs')
    for name in variants:
        if name == 'adaptive':
            for part in ['dispatch', 'adaptive']:
                subprocess.run(['git','apply',str(HERE/(part+'.patch'))],cwd=work,check=True)
        p=work/'src/elementary/gaussian.rs'
        if name=='separate':
            p.write_text(p.read_text().replace('fn runtime_denominator(a:', '#[inline(never)]\nfn runtime_denominator(a:'))
        if name=='quick':
            p.write_text(p.read_text().replace('    let adj = x.wide().adjusted();',"""    if x.exp >= 0 {
        let cutoff = if direct_tail { 100_000 } else { 18 };
        if x.coeff.bit_len() > 64 || x.coeff.as_limbs()[0] >= cutoff {
            return Break(if direct_tail { extreme(false, true) } else { limit });
        }
    }
    let adj = x.wide().adjusted();"""))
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
        for key, predicate in [('shortened',lambda s: 10<=abs(s)<64), ('full',lambda s: abs(s)<10 or abs(s)>=64)]:
            cases=[r for k,r in results.items() if predicate(float(k.split('/')[-1]))]
            print('summary',name,key,len(cases),round(stats.geometric_mean(cases),4))
        print('summary',name,len(results),round(stats.geometric_mean(results.values()),4),
              round(min(results.values()),4),round(max(results.values()),4))


if __name__=='__main__':
    subprocess.run(['rustc','-Vv'],check=True)
    with tempfile.TemporaryDirectory() as tmp:
        main(Path(tmp))
