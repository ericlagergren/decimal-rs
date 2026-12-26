"""Compare two git trees with one downstream driver on a native Linux runner."""
import csv
import os
import resource
import statistics
import subprocess as sp
import sys
import tempfile
import time
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
SAMPLES = 20
ALLOC_SUITES = {'ntt', 'scratch', 'plans'}


def run(*cmd, **kwargs):
    return sp.check_output(cmd, text=True, **kwargs).strip()


def build(src, root, alloc, plans=False):
    # The same driver also measures revisions from before the crate rename.
    if (src / 'crates/numkit/Cargo.toml').is_file():
        src = src / 'crates/numkit'
    package = tomllib.loads((src / 'Cargo.toml').read_text())['package']['name']
    lib = root / 'target/release'
    flags = ['--features', 'alloc'] if alloc else []
    sp.run(['cargo', 'build', '--locked', '--no-default-features', '--release',
            '--lib', '-p', package, *flags], cwd=src, check=True,
           env=dict(os.environ, CARGO_TARGET_DIR=str(root / 'target')))
    paths = {f.parent for ext in ['*.rlib', '*.so'] for f in lib.rglob(ext)}
    flags = ['--cfg', 'feature="alloc"'] if alloc else []
    if plans:
        flags += ['--cfg', 'plan_probe']
    if not alloc and (src/'src/interchange/reductions/borrowed.rs').exists():
        flags += ['--cfg', 'bounded_storage']
    command = ['rustc', '--edition=2024', '-Dwarnings', '-O', *flags,
               *[f'-Ldependency={d}' for d in sorted(paths)],
               '--extern', f'numkit={lib}/lib{package}.rlib']
    for counted in [False, True]:
        name = root / ('counted' if counted else 'probe')
        sp.run(command + [HERE / 'probe.rs'] + (['--cfg', 'count'] if counted else []) +
               ['-o', name], check=True)
    return command


def const_eval(commands, output):
    # Time the compiler separately from runtime calls to const methods.
    # Metadata only, no linking or dependency builds. Each process starts fresh.
    pairs = []
    with (output / 'ctfe.csv').open('w') as f:
        print('pair,base_ns,candidate_ns', file=f)
        for i in range(6):
            times = [0, 0]
            for j in [i % 2, 1-i % 2]:
                cmd = commands[j] + [HERE / 'ctfe.rs', '--crate-type=lib',
                                      '--emit=metadata', '-o', output / 'ctfe.rmeta']
                start = time.perf_counter_ns()
                sp.run(cmd, check=True)
                times[j] = time.perf_counter_ns() - start
            pairs.append(times)
            print(i, *times, sep=',', file=f)
    (output / 'ctfe.rmeta').unlink()
    a, b = map(statistics.median, zip(*pairs))
    speed = statistics.median(x/y for x,y in pairs)
    print(f'ctfe-erfc-32.25 {a:.0f} {b:.0f} {speed:.3f}x')


def stack(binary):
    # Each budget in a separate process. Only a reported stack overflow
    # counts as exhaustion. A crash or a wrong answer fails the job.
    for kib in [64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768]:
        p = sp.run([binary, 'stack', str(kib*1024)], capture_output=True)
        if p.returncode == 0:
            return kib
        if b'stack overflow' not in p.stderr:
            raise RuntimeError(p.stderr)
    raise RuntimeError('no passing stack budget')


def read(raw):
    data = {}
    for key, count, ns, digest, calls, peak in csv.reader(raw.splitlines()):
        if key in data or min(int(count), int(ns)) <= 0:
            raise ValueError(key)
        data[key] = (int(count), digest, int(ns), int(calls), int(peak))
    if not data:
        raise ValueError('missing rows')
    return data


def pairs(a, b):
    if a.keys() != b.keys():
        raise ValueError('different workloads')
    for k, row in a.items():
        if row[:2] != b[k][:2]:
            raise ValueError(f'count or result changed for {k}')
        yield k, row[2] / row[0], b[k][2] / row[0]


def compare(roots, suite, output):
    times = {}
    for i in range(SAMPLES):
        seed = str(917203+i)
        data = {}
        for j in [i % 2, 1-i % 2]:
            raw = run(roots[j]/'probe', suite, seed)
            data[j] = read(raw)
            with (output / 'samples.csv').open('a') as f:
                for row in raw.splitlines():
                    print(suite, seed, j, row, sep=',', file=f)
        for key, a, b in pairs(data[0], data[1]):
            times.setdefault(key, []).append((a,b))
    for key, values in times.items():
        if len(values) != SAMPLES:
            raise ValueError(key)
        a,b = map(statistics.median, zip(*values))
        speed = statistics.median(x/y for x,y in values)
        print(f'{key} {a:.2f} {b:.2f} {speed:.3f}x')
    for j, root in enumerate(roots):
        counts = read(run(root/'counted', suite, '917203'))
        with (output/'memory.csv').open('a') as f:
            for k,(n,_,_,calls,peak) in counts.items():
                print(suite, j, k, n, calls, peak, sep=',', file=f)
                warm_plan = suite == 'plans' and k.startswith(('warm-', 'cold-', 'mixed-'))
                if (suite not in ALLOC_SUITES or warm_plan) and calls:
                    raise ValueError(f'{k} allocated {calls} times')


def main(base, head, *suites):
    resource.setrlimit(resource.RLIMIT_CORE, (0,0))
    cpus = os.sched_getaffinity(0)
    output = Path('kernel-results')
    output.mkdir()
    with tempfile.TemporaryDirectory() as tmp:
        roots = [Path(tmp)/str(j) for j in range(2)]
        for root, rev in zip(roots, [base, head]):
            root.mkdir()
            sha = run('git', 'rev-parse', '--verify', '--end-of-options', rev+'^{commit}')
            print(root.name, sha)
            archive = root/'tree.tar'
            sp.run(['git','archive','-o',archive,sha],check=True)
            sp.run(['tar','xf',archive,'-C',root],check=True)
        print('case base_ns candidate_ns paired_speedup')
        for alloc in [False, True]:
            selected = [s for s in suites if (s in ALLOC_SUITES) == alloc]
            if not selected and 'storage' not in suites:
                continue
            commands = []
            for root in roots:
                commands.append(build(root, root, alloc, 'plans' in selected))
                binary = root/'probe'
                sections = [l for l in run('size','-A',binary).splitlines()
                            if l.startswith(('.text ', '.rodata '))]
                print(root.name, 'alloc' if alloc else 'core', run(binary,'sizes','0'),
                      'stack_KiB', stack(binary), sections)
            os.sched_setaffinity(0, {min(cpus)})
            if 'scalar' in selected:
                const_eval(commands, output)
            for suite in selected:
                compare(roots, suite, output)
            os.sched_setaffinity(0, cpus)


if __name__ == '__main__':
    main(*sys.argv[1:])
