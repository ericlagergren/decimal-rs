# Reusing decimal results

Run from the repository root with Rust, a C compiler and a local libmpdec 4 installation. MPD must contain include/mpdecimal.h and lib/libmpdec.a.

```sh
MPD=/path/to/prefix taskset -c 3 bash tools/destination/run.sh
python3 tools/destination/summary.py target/destination
```

Choose an available CPU or omit taskset. Set RUNS to change the number of processes (default 5). OUT selects the output directory. TARGET can point to an existing Cargo release directory built with the alloc feature. Use separate output directories for different revisions. PLAIN=1 uses a plain Decimal destination. BASELINE=1 calls the returning methods and overwrites one Rust variable, allowing measurement of older revisions. Neither switch changes the assignment operators or the C code.

For just the equal-width multiplication and division assignments, run

```sh
WIDE_ONLY=1 RUNS=9 OUT=target/wide MPD=/path/to/prefix taskset -c 3 bash tools/destination/run.sh
python3 tools/destination/summary.py target/wide
```

## What is timed

Each process parses 256 pairs per case and checks every Rust result against libmpdec using total ordering, including the sign and quantum. Each process then alternates the libraries for eight rounds. Every round times whole batches until at least one millisecond of operations has elapsed. The summary takes the median within each process and then the median across processes. Timings include one C call per batch. Parsing, input resets, correctness checks and serialization are outside the timers. A separate counting binary reports allocation and reallocation calls per 256 operations, including library temporaries.

- The context cases use a single pre-warmed DecimalBuffer and a single pre-warmed mpd_t. Both inputs fill the stated width and have random signs and exponents from −6 through 0. Precision equals the width except for rounding, which drops five digits. FMA computes x × y + y. The two extra addition cases have a five-place exponent gap. Exact uses two 34-digit inputs at precision 40. Unaligned uses 34 and 39 digits at precision 34.
- Assignment mutates each of 256 left operands once per batch. The C destination aliases its first input. Rust uses borrowed right operands. Before each batch Rust clones each original left value and C restores each left value with mpd_qcopy. Cloning resets Rust capacity to the current length. C can retain extra capacity. These are independent updates, so changing digits or divisors never turn later iterations into zero or infinity.
- The original assignment controls use positive integers of the stated width. Addition, subtraction and remainder use an equally wide right operand smaller than the left. Multiplication uses 3 and division uses 7. The unit case adds one. The growth case adds 1e−19 to require another decimal word.
- The assign-wide cases use the same 256 pairs for multiplication and division at each of 34, 100, 1000 and 4096 digits. Both operands are independently generated signed integers of exactly that width, with exponent zero.
- For all assignments both libraries use half-even rounding with 16 significant digits for division and 10 million digits for other operations. Products are exact. The width is the input size, even when the quotient is much shorter.
