# Compare two revisions from a downstream client

Use a Linux checkout, Python 3.11 or later and two compatible Git commits.
Run from the repository root. Replace `BASE` with the baseline commit.
Move any existing `kernel-results` directory first. The [driver](run.py)
creates a new one and builds two archives, so commit any changes you
want to measure.

```sh
python3 tools/kernels/test_run.py
python3 tools/kernels/run.py BASE HEAD scalar numeric wide moments ntt scratch plans storage
```

Select only relevant suites. `storage` requests both core and `alloc`
builds. `plans` requires `DecimalBuffer` in both revisions. The
[workflow](../../.github/workflows/kernels.yml) compares the tested
merge and its base on pull requests.

## Read the output

The same [probe](probe.rs) links against each locked release build.
Each pair shares a deterministic seed and alternates which revision goes
first. Wide and moments inputs stay fixed. Compare both medians, the median
of paired base/candidate times and variation across seeds. Repeat close
results on another host. Matching case sets, counts and fingerprints
catch regressions. Use [independent tests](../../VERIFICATION.md) to check
arithmetic.

| Output | Interpretation |
| --- | --- |
| `samples.csv` | Suite, seed, revision (0 base, 1 candidate), case, count, elapsed ns, digest and two zero placeholders. Timing has no allocation instrumentation. |
| `memory.csv` | Separate counter process. Divide allocation calls by operation count. Peak additional requested bytes cover the loop, excluding input generation and output. Scalar loops must allocate zero times. |
| `ctfe.csv` | With `scalar`, compilation time for [constant evaluation](ctfe.rs) in fresh metadata-only compiler runs. |
| Standard output | BID128 and BID256 sum/dot sizes, first successful stack budget in KiB for a dot lifecycle, executable section sizes and timing summaries. Stack attempts run in isolated processes and include thread overhead. |

For an API inventory, generate separate docs and give [inventory.py](inventory.py)
the default and allocation-backed directories in that order. Signatures
show const methods and mixed operands. Inspect source to trace dispatch.

```sh
cargo doc --locked --no-deps --target-dir target/core-doc
cargo doc --locked --no-deps --features alloc --target-dir target/alloc-doc
python3 tools/kernels/inventory.py target/core-doc/doc/numkit target/alloc-doc/doc/numkit > kernel-results/methods.csv
```

## Workload limits

- The rational cases use odd numerators and a shared power of two.
  [KernelPairs](../../proofs/KernelPairs.lean) models the schedule and
  remainder bound.
- For decimal256, compare the previous dense core layout with 32-position
  `SparseSum` and `SparseDot` only where both fit. Both `alloc` builds use
  adaptive storage. [Borrowed storage tests](../../crates/numkit/tests/decimal256_storage.rs)
  exercise full capacity separately.
- `scratch` compares decimal remainders at exponent gaps 2,097,153 and
  2,097,151. Both square repeatedly. The second also multiplies at every
  step. Widths count 19-digit words. Single products and squares are
  controls. Scratch grows to the largest request within one remainder.
  Dropping all results must restore the original live byte count.

## Reusable root tables

Run `python3 tools/kernels/run.py BASE HEAD plans` in a fresh result
directory to isolate [table reuse](plans.rs).

| Case | What to compare |
| --- | --- |
| `batch-N-K` | Setup, K products of N decimal limbs and teardown. Use K = 1, 2, 4, 8, 16 to find the break-even count. |
| `roots-L` | Allocation, generation and release of three length-L tables using the candidate generator on both sides. |
| `warm-N` and `cold-N` | One prepared product. The cold run adds a 128 MiB sweep outside the timer. Cache eviction varies by host. |
| `plain-N` and `mixed-fma` | Fresh `Decimal` destination or eight warmed multiply-adds at changing widths, including cyclic repair and full transforms. |

Read retained bytes from `batch-N-1` in `memory.csv`. The counter checks
that repeated fixed-width calls retain the first call's peak and release
it on drop. Warmed cases must make no allocations.
