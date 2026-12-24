# div19

Exact unsigned arithmetic on little-endian u64 arrays in base 10¹⁹.
The standalone crate uses core only, forbids unsafe code and has no allocator,
external dependency or global tuning state. All public arithmetic and workspace
functions are const. The tests, benchmark and proof tools run separately.

```rust
use div19::{div_rem_with_scratch, div_scratch_len, BASE};
let mut u = [BASE - 1; 256];
let v = [BASE - 1; 128];
let mut q = [0; 129];
let mut work = [0; div_scratch_len(256, 128)];
let (qn, rn) = div_rem_with_scratch(&mut u, &v, &mut q, &mut work).unwrap();
assert_eq!((qn, rn), (129, 0));
assert_eq!((q[0], q[128]), (1, 1));
```

Supply as many quotient slots as the significant length difference plus one,
or zero if the dividend is shorter. The remainder replaces the dividend.
Zero has length zero. Unused output slots are cleared. Use mul_into for
equal-width multiplication with a double-width output and mul_scratch_len
for sizing. Reuse the caller's scratch across operations. A short buffer
selects a smaller algorithm. div_rem keeps the original zero-workspace API.
Only the workspace APIs can take the recursive path.

## Algorithms

Difference-form Karatsuba uses the larger low half for odd sizes and writes
the low and high products into the output. Only the differences and middle
product need scratch. The multiplication leaf splits the product before the
carry arrives. Karatsuba alone uses at most 6n scratch words for n-limb factors.

The Burnikel–Ziegler variant splits the quotient into two blocks, handles a
partial leading block first, and reuses the same workspace at every level.
For m divisor limbs and k quotient limbs, k ≤ m/2 selects a truncated
divisor directly when k is large enough. Both operations keep one extra
limb in the high divisor prefix. This removes full normalization and padding.
The exact direct kernel is documented in [BASECASE.md](BASECASE.md).

Let C = B^k and L = B^(m−k−1), with B = 10¹⁹. Write the divisor as
V = DL + E, and the active numerator as A = PL + F with A < CV.
Then D ≥ C. The estimated block q is min(C−1, floor(P/D)).
A prefix equal to D in the top m-limb window triggers saturation.
Otherwise the prefix division is exact. In either case −V < A − qV < V.
In the regular case qE < CL ≤ DL, and the residual is below DL.
At saturation the upper bound follows from A < CV, and the same lower
bound applies. Subtract qE in two passes over disjoint product intervals,
then correct a negative residual by adding V and decrementing q once.
A guard limb holds either the nonnegative sign or B−1 after subtraction.
There is no dependence on the divisor's leading digit for this bound.

For significant lengths n ≥ m ≥ 2 the division workspace is bounded by
3w + PLAN.mul_space(w) words for recursive division, where
w = min(n−m, ceil(m/2)). Automatic reciprocal division uses 21m+6 words. Stack depth is logarithmic. No large automatic
arrays are created in the library. All arithmetic is variable-time.
With Karatsuba, balanced recursive division takes O(m^log₂3) operations.
The truncated path takes O(ceil(m/k) k^log₂3 + m) at large k and direct
division takes O((n−m+1)m). Trim redundant high zeroes before sizing scratch.

## Large coefficients

The workspace APIs use PLAN. Use mul_with_plan or div_rem_with_plan to change
the large algorithm cutoffs. Plan::base(DEFAULT) selects the earlier kernels,
as do the original mul_tuned and div_rem_tuned functions. Size buffers with
plan.mul_space(n) and plan.div_space(n, m). All sizes are counts of u64 words.

* Toom-3 evaluates at 0, 1, −1, 2 and infinity. It stores endpoint products
  in the output and uses exact short division by 2 and 3 for interpolation.
  The scratch bound is 8n for the Toom-only path.
* The NTT uses one transform coefficient per limb and three primes below
  2⁶². For n ≤ 2²⁶ the product of the primes exceeds n(B−1)². Thus the
  mixed-radix CRT recovers every convolution coefficient exactly. The final
  carry pass splits the mixed-radix representation without a 192-bit type.
  Scratch is 4n + 3L words for L the next power of two at least 2n.
  Above the limit the full transform is skipped. Smaller subproducts can
  still use transforms. PLAN avoids doubling L for up to four extra limbs
  by multiplying the prefix and adding the extra rows separately.
* Reciprocal::new(d, storage, scratch, PLAN) prepares μ = floor(B^(2m)/d).
  Supply m+2 words of persistent storage and reciprocal_scratch_len(m)
  temporary words. Reuse the temporary space for inv.div_rem(u, q, scratch).
  The inverse borrows the storage and divisor. A leading partial quotient
  window still uses ordinary division. Preparing once saves setup on each
  subsequent call for the same divisor.

For h = ceil(m/2)+2 and H = B^h, Newton starts from the exact inverse s
of the high h limbs, using direct division below 25 limbs. Set C = B^m
and E = CH − ds. The real estimate sC/H + sE/H² falls short of C²/d by
E²/(dH²). Since |E| < BC, d ≥ C/B and H² ≥ CB⁴, the gap is below one.
Floor the signed correction, then compare d times the next candidate with C².

For each full window A < dC, Barrett computes
q = floor(floor(A/B^(m−1)) μ / B^(m+1)). The residual is in [0,3d),
so at most two subtractions of d finish the block. No normalization,
floating point or approximate remainder is needed.

### Selection

| Target | Toom-3 | NTT | Toom fallback after 516 |
|---|---:|---:|---:|
| x86-64 | 320 | 448 | 517–703 |
| AArch64 | 160 | 384 | 517–575 |

The [multiplication sweep](https://github.com/ericlagergren/decimal-rs/actions/runs/51543142279)
used 20 sizes, 13 Toom candidates and 9 paired trials. The largest threshold
within 1.5% of the minimum geometric mean was selected. The
[comparison](https://github.com/ericlagergren/decimal-rs/actions/runs/51543624917)
added transform boundary cases and compared full division cost with and
without inverse setup. The padding exceptions and inverse cutoffs are
heuristics. The [first verification run](https://github.com/ericlagergren/decimal-rs/actions/runs/51544549040)
found a benefit even at four full windows on larger power-of-two widths.
The default now prepares a reciprocal for m ≥ 2048 with at least four
full windows when the transform is at least 7/8 full or the prefix needs
at most four extra rows. Other widths need 12 windows. At five to eight
limbs over a power of two the half-width BZ products still avoid doubling,
so the default keeps BZ. Use newton_blocks = 1 to bypass this heuristic. At 2m/m, setup lost to recursive division across
the tested grid. Applications reusing a divisor can opt into Reciprocal
independently of these cutoffs.

## Earlier calibration

[Native calibration run](https://github.com/ericlagergren/decimal-rs/actions/runs/51541127785)
used Rust 1.100.1 release builds. The table lists the largest tested
threshold within 2% of the best geometric mean for each sweep.

| Native runner | Karatsuba | Balanced split | Truncation |
|---|---:|---:|---:|
| x86-64 Xeon Platinum 8573C | 16 | 96 | 40 |
| AArch64 Neoverse V3 | 24 | 128 | 64 |

The first threshold counts factor limbs. The other two count quotient limbs
after handling the first potential quotient digit, bounded by divisor length
for multi-block inputs. The direct path still handles very short quotients.
Other targets inherit the x86-64 defaults without a native performance claim.
Use div_rem_tuned or mul_tuned to override these choices.

The calibration program tests 21 multiplication sizes, 34 balanced and
near-balanced shapes and 45 short-quotient shapes. Each uses one warmup and
31 paired samples on generated inputs. The candidate order is shuffled.
Every output is compared to direct arithmetic. The per-shape score is the
median paired time relative to direct arithmetic. Each shape has equal weight
in the geometric mean. Multiplication is tuned before recursion, then
truncation. The 20 evaluation shapes use a different seed. They measure
caller-supplied, reusable scratch, including the dividend copy and validation.
These are single-host results per architecture. They do not characterize
all CPUs or production workloads.

## Reproduction

```sh
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
cargo test --offline --release
python3 oracle.py
python3 -m pip install z3-solver==4.15.4.0
python3 proofs/verify.py
cargo build --offline --release --example calibrate
VERIFY_DEFAULT=1 taskset -c 0 target/release/examples/calibrate >native.log 2>medians.csv
```

Choose a CPU permitted by the host. Without VERIFY_DEFAULT the final comparison
uses the sweep's picks. With it, the comparison uses compiled defaults. Rows
prefixed RAW list stage, divisor or factor width, extra dividend limbs,
threshold or variant, trial and nanoseconds per operation. Evaluation labels
0 and 1 identify direct and selected division. The threshold usize::MAX
disables the algorithm being swept.

The [Z3 checks](proofs/verify.py) prove bit-vector carry and borrow properties,
arithmetic lemmas for multiplication, the truncated quotient bound, saturation,
correction, block composition and size bounds. The proof uses unbounded
mathematical variables and real relaxations where valid. It assumes contracts
for recursive calls. It does not verify the Rust implementation end to end.
The Python oracle forces low thresholds and compares against integer divmod.


For the large algorithms, run the following from the same directory.

```sh
python3 proofs/large.py
cargo build --offline --release --example large
target/release/examples/large >sweep.log 2>sweep.csv
PHASE=verify target/release/examples/large >wide.log 2>wide.csv
```

Pin the process to one allowed CPU with taskset on Linux for comparability.
RAW rows contain stage, factor or divisor width, full quotient windows,
variant, trial and nanoseconds. Multiplication variants 0–3 use Karatsuba,
Toom-enabled, forced NTT and PLAN. Division variants 0–4 use recursive
division with the new multipliers, Newton including setup, prepared Barrett,
PLAN and the earlier Karatsuba-based recursive division. Variant 4 runs
through 8192 limbs on balanced inputs. Compare paired timings within each
shape. Setup rows separately time reciprocal construction.

[Additional proof checks](proofs/large.py) cover interpolation, workspace,
Montgomery bounds, butterfly identities, CRT reconstruction, Newton error
and Barrett correction. Lucas certificates and exact root-order checks use
the moduli from the Rust source. These are arithmetic contracts. They leave
array indexing, loop refinement and full program equivalence to testing.
