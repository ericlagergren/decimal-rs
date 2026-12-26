# Measure destination reuse

Compare a reusable `DecimalBuffer` with a warmed libmpdec destination.
Run from the repository root with Rust, a C compiler and a libmpdec 4
prefix containing `include/mpdecimal.h` and `lib/libmpdec.a`. Select a
free Linux CPU or omit `taskset`.

```sh
export MPD=/path/to/prefix
taskset -c 3 bash tools/destination/run.sh
python3 tools/destination/summary.py target/destination
```

[run.sh](run.sh) builds a timing executable and a separate allocation
counter. Use a fresh output directory for each configuration. The
[summary](summary.py) reads every `time-*.csv` and `counts.csv` there.

| Setting | Effect |
| --- | --- |
| `OUT` | Output directory, default `target/destination` |
| `RUNS` | Number of timing processes, default 5 |
| `TARGET` | Existing Cargo release directory built with `alloc` |
| `PLAIN=1` | Use a `Decimal` destination for context calls |
| `BASELINE=1` | Overwrite a variable with the returned result, compatible with earlier revisions |
| `WIDE_ONLY=1` | Run only equal-width multiplication and division assignments |

```sh
WIDE_ONLY=1 RUNS=9 OUT=target/wide taskset -c 3 bash tools/destination/run.sh
python3 tools/destination/summary.py target/wide
```

## Read the results

Each process checks 256 pairs per case against libmpdec using total order,
including sign and quantum. Eight alternating rounds time whole batches
for at least 1 ms each. Report the median within processes and then across
processes. Timers include one C call per batch. Parsing, resets, checks and
serialization are outside. Allocation and reallocation counts include
temporaries and cover 256 operations.

| Case | Inputs and destination |
| --- | --- |
| Context | Warm one buffer and one `mpd_t`. Use random signs, exponents −6 to 0 and precision equal to input width. Rounding drops five digits. FMA computes x × y + y. |
| Addition with exponent gap 5 | Two 34-digit operands at precision 40 for an exact sum, or 34 and 39 digits at precision 34 for unaligned input. |
| Assignment controls | Positive integers. Add, subtract and remainder use a smaller operand of equal width. Multiply by 3, divide by 7, add 1 or force growth with 1e−19. |
| Wide assignment | The same signed exponent-zero pairs for multiplication and division at 34, 100, 1,000 and 4,096 digits. |

Assignment changes each left operand once. Rust clones the original left
value and borrows the right. C restores the first input with `mpd_qcopy`
and aliases it as the destination. C may retain spare capacity across
resets. Rust cloning resets capacity to length. Both use half-even,
16 significant digits for division and ten million for other assignments.
`PLAIN` and `BASELINE` leave the assignments and C implementation unchanged.
