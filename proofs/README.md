# What is proved

Run `tools/prove.sh` from the crate root. The [workflow](../.github/workflows/proofs.yml)
pins the Linux x86-64 binaries and Rust toolchains. Building the library needs
no verifier. The checks below make separate claims about production code and
mathematical models.

## Production Rust

| Checker | Scope | Claim |
| --- | --- | --- |
| Kani 0.69.0 | [BID words](../src/proofs/interchange.rs) | Every 32-, 64- and 128-bit pattern matches a separate field specification. Checks sign, class, quantum, coefficient, NaN kind and payload, predicates, canonical bits, preservation of decoded fields and idempotence. |
| Kani | [U512 inputs and outputs](../src/proofs/wide.rs) | For all eight-limb inputs, the zero tests, compact-path predicate, low word, checked narrowing and re-expansion agree with the little-endian representation. The production digit count gives the defining decimal interval, with one digit for zero. |
| Rust const evaluation (Kani build) | [Powers of ten](../src/proofs/wide.rs) | Check the unit entry and divide each of the other 154 entries by ten, high limb first. Each has zero remainder and recovers its predecessor. |
| Kani | [Fixed and compact arithmetic](../src/proofs.rs) | Checked add and subtract including overflow for every raw pair at scale 2 for Fixed32 through Fixed128. Signed magnitude conversion, Fixed96 range and round trip, every four-word DotNetDecimal representation, eight rounding decisions and the shared digit count for every u128. |
| Kani | [Interchange cuts](../src/limbs.rs) | The digit count that selects each decimal cut gives the defining decimal interval for every magnitude below 10^35 in two limbs, 10^71 in four and 10^143 in eight. |
| Kani | [Signed reduction bins](../src/interchange/reductions.rs) | For any two in-range bins and incoming carry from −1 through 1, accumulation preserves the exact total and bounds the updated bin and outgoing carry. |
| Kani | [Scoped status](../src/interchange/context.rs) | For arbitrary parent, child, nested and trap masks, checks flag accumulation, restoration of traps and rounding mode, trap reporting and clearing. |
| Kani | [Fixed256](../src/fixed/wide/proofs.rs) | All signed add/sub pairs against independent i128 columns, overflow, negation, ordering, raw layout, i128 extension and signed narrowing from every U512 magnitude. Accepted magnitudes round-trip through the production decoder. |
| Kani | [Runtime scales](../src/fixed/scaled/proofs.rs) | Scaled96 and Scaled128 construction, field expansion and negation for any i128 and i32. The first candidate scale maximizes the digit budget subject to the preferred quantum. |
| Verus 0.2026.12.20.7c69201 | [Rounding](../src/midpoint.rs) | For every u128 numerator and positive divisor, either sign and every mode, rounded division matches the unbounded integer rule. Separate quotient and remainder inputs require a proper remainder. Increment overflow returns None. |
| Verus | [Discarded digits](../src/midpoint.rs) | For any u128 and positive even divisor, `cut_compact` returns the floor quotient, inexactness and midpoint relation with a sticky bit. Both widths use the verified `with_tail` rule given a correct remainder comparison. |
| Verus | [Wide shifts](../src/bounded/limbs.rs) | For every eight-limb input and tail, division by any positive u64 gives the exact long division identity and a proper remainder. For every nonnegative i64 shift, the decimal cut gives the floor quotient, lost bit and midpoint relation. Nonpositive shifts pass through unchanged. |
| Verus | [Value cuts](../src/bounded/cut.rs) | Check adjusted exponent, exact zero, the significand extraction given the derived precision bound, and checked narrowing of the quotient. |
| Verus | [Format::round](../src/interchange/rounding.rs) | For decimal32, decimal64 and decimal128 in both encodings, checks the selected quantum, carry, signed zero, clamping, directed overflow and complete status mask under the cut contract below. Only decimal128 division still uses it. Everything else that can meet the exponent limits uses the limb rounding below. |
| Verus | [Full decimal128 division](newton.rs) | Given two 34-digit coefficients, either reciprocal seed, the Newton step and single correction yield the exact scaled quotient, remainder and decimal shift. |
| Verus | [Shorter decimal128 division](short_division.rs) | For any two nonzero coefficients up to 34 digits, given their digit counts and decimal powers, the production kernel produces a 34-digit quotient, proper remainder and shift from 0 through 67. |
| Verus | [Preferred exponents](preferred.rs) | The decimal128 exact shortcut removes only zeros introduced by scaling. Its exponent, coefficient, sign and flags agree with the wide rounding rule on success. |
| Verus | [Reciprocal division](../src/interchange/reciprocal.rs) | Exact 128 × 128 product and four-limb layout. Both word sizes recover the Euclidean quotient and remainder with one correction given the table and dividend bounds. |
| Rust const evaluation (unit tests) | [Reciprocal table](../src/interchange/reciprocal.rs) | Each of the 34 wide and 18 narrow multipliers satisfies its defining inequalities. |
| Verus | [Limb division steps](../src/limbs/steps.rs) | For every limb count N: sums, differences and products with one limb, with their carries. The word inverse for every divisor with its top bit set and the pair inverse for every such u128. The two-by-one and three-by-two quotients and one step of long division, for divisors of any length up to N limbs, return the Euclidean quotient and a proper remainder. |
| Verus | [Limb products](../src/limbs/product.rs) | For every limb count, the 2N-limb product is exact and the truncated product is the remainder modulo 2^(64 N). |
| Verus | [Limb division](../src/limbs/long_division.rs) | For every limb count up to 1,024: bit lengths and shifts. Division of 2N limbs returns the floor quotient and the shifted remainder whenever the quotient fits N limbs, through each of the one-limb, two-limb and general paths. Prepared powers of ten hold 10^k, are refused only when 10^k does not fit, and divide exactly. |
| Verus | [Sums for means](../src/limbs/sums.rs) | For up to 2^64 terms and exponents within 2^61: a sum that accepts a term changes by exactly that term, at every finer exponent, and cannot overflow. The final difference has the exact magnitude and sign. For operands of up to 16 limbs, the quotient is the floor in its decimal unit, is at least 10^80 and fits eight limbs, and the tail tells whether it is inexact. |
| Verus | [Limb cuts](../src/limbs/cuts.rs) | For up to 1,024 limbs: every table of powers or reciprocals that compiles is sound for its precision. A cut through a sound reciprocal returns the exact quotient and remainder for every dividend below the divisor times 10^p, for divisors of up to 2N limbs. For up to eight limbs, digit counts are exact for every value that the table of powers covers. |
| Verus | [Final limb rounding](../src/interchange/finish/steps.rs) | For all five widths from 32 to 256 bits, every magnitude of up to 512 bits and every mode: `round` returns the quantum, coefficient, sign and complete status mask of the exact number, rounded once. This covers the tail, cuts longer than the tables, the carry, signed zeros, clamping, gradual underflow with tininess before rounding, and directed overflow. `shortened` returns the same result exactly when it applies. For 32 to 128 bits the contract implies that of `Format::round`. The result can use its own tables or those of 256 or 512 bits. |
| Rust test | [Tables of the layouts](../src/interchange/kernel/layout/tests.rs) | Each power, reciprocal and limit that the limb rounding reads satisfies the statement that Verus takes for granted, in independent arithmetic of 1,088 bits. |
| Verus | [Limb decisions](../src/limbs/decisions.rs) | For every limb count, the last decimal digit and the rounding decision of all eight modes. |
| Verus | [Rounding in the kernel](../src/limbs/nearest.rs) | For up to eight limbs, in every rounding mode: an exact magnitude times a power of ten is rounded once to the precision, with the carry to the next power of ten, the exponent limits, and the ROUNDED, INEXACT and SUBNORMAL conditions. The digit count always selects a table entry that covers the magnitude. For any number of limbs, a quotient rounds by its remainder. |
| Verus | [Sums and products in the kernel](../src/limbs/align.rs) | For up to eight limbs, in every rounding mode: the sum of two signed numbers with coefficients of at most P digits is the exact sum, rounded once, for exponents at any distance. This includes the sign of an exact zero. The product of two such coefficients is the exact product, rounded once. The tables of all five layouts meet the requirements. |
| Kani | [Standard library](../src/limbs/steps.rs) | The specifications that the limb proofs assume: overflowing_add and overflowing_sub for every pair of u64 and u128, div_ceil by 64 for every u32, and pow for ten up to 10^19. |
| Verus | [Normal shortcuts](../src/interchange/fast.rs) | Given a full-precision quotient and a proper remainder, the reduced paths match the wide result relation, including exponent carry and the entire mask. |
| Verus | [Value::scaled](../src/bounded/scaled.rs) | Checks the unsigned result and exact Range/Inexact error selection, including overflow on multiplication and rounding under the same cut contract. |
| Rust const evaluation | [DPD declets](declets.rs) | All 1,000 encodings and 1,024 decodings agree with a separate decoder driven by selector bits. Checks canonicalization of all 24 redundant encodings. |

The BID specification uses literal field widths and biases, independently of
the codec and its layouts. Comparing against an expected raw word detects errors that could
cancel in a round trip. These checks cover BID encoding through canonicalization.
Whole-word DPD packing and cross-declet composition remain open.

The [proof script](../tools/prove.sh) runs Kani with and without alloc.
Pull requests pass `--alloc-only`, which skips the run without it.
Each run lists the harnesses and reports the verified total. The bounds
are three for the narrow arithmetic loops, six for four-limb product cuts,
nine for BID (including integer powers), ten for the eight-limb digit
comparisons, and 33 or 65 for bytewise comparisons of 32- or 64-byte
coefficients. Unwinding assertions stay enabled. Other
fixed scales are separate instantiations outside the scale-2 harnesses.

The Scaled128 storage harness checks reconstruction from arbitrary native
coefficient bytes and an independent scale, including the inverse of the
constructor. A compile-time assertion checks the 20-byte array stride.

The runtime candidate proof quantifies over every preferred i64 scale, an
arbitrary competing i32 scale and every adjusted exponent at least
`i64::MIN + 39`. This leaves headroom for subtraction in the digit budget.
The budget is 29 or 39 decimal digits. A signed binary coefficient can
still overflow at that scale. The retry bound below concerns capacity,
leaving the choice of when to retry and the exactness error to be verified.

The [Scaled256 harnesses](../src/fixed/scaled256.rs) check both directions
between four arbitrary words and the four native byte arrays, preserving
every signed scale. A compile-time size assertion checks the 36-byte stride
on each target. The bytes within a word are private to the target.

### Numeric coefficient storage

The [storage harness](../src/fixed/numeric.rs) takes arbitrary 256-bit
words and checks truncation and sign extension against a shift specification
at one precision for every byte width from 1 through 32. Packing and
unpacking depend only on width and the choice of compact or wide path.
The 38-digit harness checks construction, addition, subtraction and negation
against checked signed arithmetic and the decimal bound. The 76-digit
harness checks the full-width acceptance condition. The
[regression test](../tests/numeric.rs) checks both endpoints and the
minimal signed byte count for each of the 76 precisions. These arithmetic
harnesses cover selected precisions, not every operation at every precision.

[Numeric.lean](Numeric.lean) shows that every in-range rounded magnitude
through 38 digits fits the signed compact kernel and that remainder stays
within the dividend's precision. The Kani boundary harness compares the
compact and wide precision checks on arbitrary i128 results at 1, 9, 18,
19 and 38 digits and verifies signed and magnitude ordering on accepted inputs.
For wider division the equal input scales cancel, leaving the output scale
as the shift in [MixedScale.lean](MixedScale.lean). These arguments assume
the shared kernels round correctly. Differential tests check their composition.

### Fixed256 fused addition

The [alignment harness](../src/fixed/wide/proofs.rs) checks the production
`combine` step for every U512 integer part, every four-word addend magnitude,
both signs and every tail class. A separate column addition checks overflow.
For successful results, a separate column calculation checks the exact
sum by moving negative terms to the other side of the equality. It checks
the fractional position, every integer word and the final carry. A ten-iteration unwinding bound covers
the eight columns and exit checks.

The Rust harness represents zero, below half, half and above half by
0, 1, 2 and 3 quarters. The [Lean proof](Fused.lean) shows why these four
representatives suffice when the only fractional information passed to
`combine` is the lost bit and the comparison with half. In particular a
sign change with a nonzero fraction borrows one unit and replaces the
fraction by its complement. The connection between the harness and Lean
is manual. The input product, decimal shift and final rounding increment
still require separate end-to-end verification.

## Rounding and conversion contracts

The [Verus harness](rounding.rs) compiles the production methods, rounding
modes, format limits, flag constants and error variants. The proof checks the
requested shift against a separate specification. A shift of zero cannot
resolve an implicit fraction, so an input with a sticky tail must have an
explicit guard digit unless overflow is already certain. For fixed scales,
when the sum of exponent and scale is nonnegative, the proof also accepts
a sticky coefficient larger than `u128::MAX`, or a nonzero coefficient
when the sum exceeds 38. The integer part alone then forces `Range`.
Exact zeros take a separate path.

For nonzero interchange inputs, the model admits 1 through 155 coefficient
digits and exponents from `i64::MIN + 40` through `i64::MAX - 155` to leave room
for adjusted exponent arithmetic. This covers the interchange exponent ranges.
The proof derives a bound on the quotient from the decimal interval for the
input coefficient. It verifies the signed output fields and **all 16 bits**
of the returned mask using independent bit positions. In particular, the
eight unrelated conditions and the two reserved bits stay clear.

| Condition | When raised |
| --- | --- |
| Clamped | Exact zero outside the quantum range, nonzero rounded to zero, or an exponent folded down without overflow |
| Rounded | Digits discarded, including zeros, or overflow |
| Inexact | A nonzero fraction discarded, or overflow |
| Subnormal | Nonzero magnitude tiny before rounding, even if the result rounds up to normal |
| Underflow | Tiny before rounding and inexact |
| Overflow | Rounded magnitude outside the finite range, including carry past the largest finite coefficient |

For fixed scales, the contract covers every i64 exponent and signed i32 scale, both
signs, all modes and exact conversion. The specification forms the sum
of the exponent and scale in mathematical integers. The code checks both
bounds before addition, including extreme inputs whose sum would overflow
i64 in either direction. This covers the sign-extended i16 fixed scales,
the i32 runtime scales and the 0 through 28 scale of DotNetDecimal.
An oversized quotient takes precedence over inexactness. If the quotient fits, exact conversion rejects a nonzero
remainder with `Inexact`. Rounded conversion checks for overflow again on the
increment. `Value::scaled` returns an unsigned magnitude or a conversion error.
It has no status register. The destination performs signed narrowing separately.

### From limbs to the rounding decision

The [limb lemmas](limb_math.rs) interpret the eight words in little-endian
order. Each step of long division appends a limb to a proper remainder.
The resulting two-word dividend fits in u128 and its quotient fits in u64.
The loop maintains the exact quotient and remainder identity for the prefix
processed so far.

Each pass drops at most 19 digits. If the previous remainder was `x` modulo
`a` and the next remainder is `y` modulo `b`, the combined remainder is
`y*a + x` modulo `a*b`. Since `b` is even and `0 <= x < a`, the lower block
can only affect the side of half at a tie. The proof checks the accumulated
lost bit and the final midpoint against a **single** mathematical division.
It includes dispatch to the u128 path and the shortcut beyond 154 places.

The rounding specification derives the requested shift from the input.
Verus checks the production cuts against this specification, including the
quotient bound before low-word extraction. For fixed scales the specification
uses the full mathematical exponent, even when the requested shift exceeds 2^63.
It proves that capping the shift at 155 preserves all three cut fields and
that early range rejection agrees with the unbounded product.

### Limb kernel division

The [limb lemmas](limb_steps.rs) read an array of any length as a
base-2^64 integer. The inverse starts from a table with nine leading bits.
Verus checks how the table is computed and bounds the error after each Newton
step, so the last step corrects at most one unit. The quotient steps
estimate from an inverse and correct at most twice, as in Möller and
Granlund, Improved division by invariant integers.

A step of long division estimates a digit from two divisor limbs. The proof
covers equal leading limbs, a remainder that needs one bit more than two
words, and adding the divisor back. Each step requires a normalized divisor,
a matching inverse and a proper remainder.

The [loop lemmas](limb_loops.rs) show that every caller supplies them. The
shifts split the scaled dividend into a proper remainder and N lower limbs,
and each step of the loop moves one digit into the quotient. On x86-64 a
one-limb division uses the native instruction. The choice is opaque to Verus,
so it checks both paths. The table of powers in `Divisor::table` consists of
verified entries, but its loop is only checked by the compiler. Square roots
and the type kernels remain outside.

### Exact sums

The [sum lemmas](limb_sums.rs) read both signed sums in units of any finer
power of ten, so lowering the exponent changes neither. Each term is below
2^top, which leaves the last limb for the carries. The quotient scales one
operand by a power of ten from the bit lengths. Two rational bounds on the
binary logarithm of ten, checked for one period and extended by induction,
keep the quotient between 2^266 and 2^290.

Verus checks neither the loops over the inputs, which decode each type and
call these functions, nor the removal of trailing zeros and the final
rounding. The windowed sums for distant exponents also remain outside.

### Limb cuts

A reciprocal stores s = floor(log2(d)) and c = floor(2^(64 N + s) / d) for a
power of ten d. The [cut lemmas](limb_cuts.rs) show that one inequality,
2 × 10^p × d <= 2^(64 N) × (d - 2^s), makes the estimate exact or one low for
every quotient below 10^p. Near and far cuts share this lemma.

The tables are built at compile time and check their bounds with `check`,
which stops the build. Verus takes the condition for granted after each
call, so the theorem is about tables that compile. The digit estimate is
checked for each bit length up to 1,024. The proofs of both roundings below
show that each dividend is in the range of its table entry. Other callers of
the cuts are not checked.

### Final limb rounding

The [specification](limb_rounding.rs) states the result over unbounded
integers. It counts the digits, drops the least number of places that meets
the precision and the smallest exponent, rounds the quotient once, and then
applies the largest exponent. A tail stands for a positive fraction below the
last unit and needs a dropped digit. Exponents range from `i64::MIN + P` to
`i64::MAX - 155` for a precision of P digits. A zero accepts every exponent.
The specification fixes the result and the status uniquely, and
[examples](limb_layouts.rs) evaluate it for a tie, a carry, underflow and
overflow.

The production functions are generic, and so are their proofs. They depend on
a layout only through two predicates, `shape` and `tables`. `pairings`
establishes these for every pair of a result and a table that the crate uses,
and for each result with its own tables. `agrees` shows that `Format::round`
could be replaced: its input condition and an equal limb result imply its
contract.

Verus cannot read constants that the compiler computes with loops. Five
axioms, `entries_32` through `entries_256`, state the lengths and entries of
the tables of each layout. A [test](../src/interchange/kernel/layout/tests.rs)
checks the same statements for every entry. The limb cuts above also prove
the functions that build the tables. All other parameters, such as the
precision and the exponent limits, follow from the storage size in Verus.

The proof does not cover the [callers](../src/interchange/finish.rs) that
choose the limb count for an intermediate, nor the path for exact magnitudes
of up to 128 bits, nor the path for 256-bit results that already fit. The
last one uses a comparison that is [proved](../src/bounded/accumulate.rs) on
its own. Tests compare all of them with an independent model.

### Rounding in the kernel

The [rounding lemmas](limb_nearest.rs) define rounding on integers: the floor
of v / 10^k, plus one if the remainder is nonzero and the mode moves away
from zero. The postcondition of `round` states that definition, with the k
for which the quotient has P digits.

`round` requires tables that reach the precision and a magnitude below
10^(P + C - 1), where C is the length of the table of cuts. Each layout
checks the lengths at compile time. Verus does not check the choice between
infinity and the largest number after an overflow, or the encoding of the
result.

### Sums and products in the kernel

If the exponents are more than P + 1 apart, `sum` cuts the smaller operand
instead of padding the other one further. A nonzero tail moves the last digit
of the cut operand off 0 and 5. The [alignment lemmas](limb_align.rs) show
that the short sum is then less than one unit from the exact one, and not a
multiple of five. Every boundary between two rounded results, ties included,
is a multiple of five in these units, so that both sums lie strictly between
the same two boundaries.

The proof takes decoded operands. [`served`](limb_limits.rs) shows that the
tables of each layout suffice, given the axioms on tables above. Verus does
not check decoding, the sum of the exponents of a product, the shortcut for
two coefficients of one word, or the alignment of fused multiply-add and of
sums of products. Of the proved code these use `combine` or, for two terms
with the same sign, only the final rounding.
[Next to the exponent limits](../src/interchange/kernel/edge.rs) they use the
final limb rounding, whose proof takes the exact magnitude for granted.

### Exact terms and alignment

[Multiply-add and subtraction](../src/bounded/accumulate.rs) use a single
base-2^64 loop. [Its invariant](accumulate.rs) relates the processed low
limbs and the outgoing carry to the mathematical value, including the
initial borrow for opposite signs. The proof bounds every intermediate
and rules out a lost final carry for each use.

[Term production](../src/bounded/terms.rs) covers u128 coefficients and
input exponents within ±2,500,000,000, including all interchange fields
and signed i32 scales. Products have at most 78 digits. For sums of two
exact terms of up to 78 digits, [the proof](terms.rs) checks the alignment
quantum, signs including exact cancellation, and which fractional part is
discarded. At most one operand loses a fraction. In that case the other has
81 explicit digits and the result retains at least 80 even after a borrow.
The production [rounding calls](../src/interchange/terms.rs) discharge
the input contract for exact compact results and for quotients. Interchange
sums, products and fused multiply-adds use the kernel above instead.

### Division and preferred exponent

[Value::quotient](../src/bounded/division.rs) accepts two nonzero u128
coefficients, the same exponent bounds as products and precisions 1 to 84.
[Verus](quotient.rs) proves that the scaled numerator is below 10^124
and that its floor quotient is at least 10^p. It covers checked u128
scaling and both one- and two-limb divisors on the U512 path. For a
two-limb divisor, the high-limb estimate is corrected until the residual
is in range. The verified residual includes the wrapping subtraction
when its left operand needs 129 bits.

For a requested scale, the runtime-scale types compute the shift as the
output scale plus the divisor scale minus the dividend scale. For shifts
0 through 77, `Value::quotient_at` divides at that quantum. Verus checks
the numerator bound, exact quotient and remainder, and rounding against
the rational midpoint for all modes, including unsigned overflow. The
caller computes the shift and performs signed narrowing separately.
Other shifts use the guarded quotient. Equal nonzero coefficients can
return a unit at the preferred exponent under the same quotient contract.

The sticky bit is exactly the nonzero-remainder predicate. An exact
quotient sheds trailing zeros only up to the preferred exponent. The
proof checks its value after stripping and the stopping condition.
The interchange fallback calls the verified rounding method with those
fields. For fixed scales, [the input lemmas](terms.rs) cover any target
exponent with a 39-digit budget and the 29-digit cap of the .NET fit
loop with a 30-digit budget. They do not verify the scale-selection code.

### Interchange shortcuts

The [equivalence proof](fast.rs) relates a direct remainder to a wide
coefficient that retains any positive number of additional decimal places.
For a direct fraction `rem/d` and `t = 10^k`, the wide value retains
`floor(rem*t/d)` extra units and records whether the division left a
remainder. The proof derives the wide digit count, shift, lost bit and
midpoint comparison. The two paths then share the same signed result and
flag specification. This includes discarding only zeros in a product or
sum. The smaller division shortcut requires a nonzero remainder.

A p-digit quotient at Etiny is normal. The reduced path rejects smaller
exponents and reserves room for a carry by rejecting Etop and above.
For any exact magnitude at Etop with at least p+1 digits, the proof checks
that the wide result is exactly the directed overflow result. This includes
compact fused products that reach addition with multiple excess digits.

### Reciprocal reduction

The [reciprocal proof](reciprocal_math.rs) works in unbounded integers.
For a dividend below the divisor times 10^16 (narrow) or 10^34 (wide),
the shifted dividend fits a word. Both truncations underestimate. The
combined error bound puts the first residual in `[0, 2d)`, so a low-word
wrapping subtraction is exact and at most one correction is necessary.
Verus checks the production shifts, multiplication, carries, low-word
subtraction and correction, including conversion to and from four limbs.

The table is checked separately by `cargo test --lib`. For each shift
factor x and word radix B, the test build multiplies the actual stored
multiplier c back by the divisor d and checks `c*d <= B*x < c*d+d`.
It checks the decimal recurrence, shift and error bounds as well.
The correspondence between these assertions and the Verus table predicate
is manual.

The composition harness calls the production reducers and normal shortcut
on an exact wide magnitude. Given the number of excess digits and matching
table entry, it derives the dividend bound, full precision of the quotient
and equivalence to wide rounding, including every status bit on success.
It also checks exactly when the shortcut must defer.

Kani checks the number of excess digits for compact inputs against
the shared u128 table. For sums that need more than 18 places discarded,
the smaller formats defer. For decimal128 at most five places can be
discarded from a u128. Kani checks the four thresholds in the compact
decimal128 product path against the sum cut for every such input. For
products in the smaller formats, at most p digits can be discarded.
Sums and smaller products share the allocation-free digit counter with
the arbitrary-precision module.

For every 35–68 digit four-limb magnitude, Kani checks the production
decimal128 cut against the separately certified U512 powers. An independent
limb comparison checks both ends of the resulting decimal interval. The
proof includes magnitudes that cannot be factored into two decimal128
coefficients. The connection to the Verus harness, table lookup and caller
dispatch remain manual.

### Division of two 34-digit coefficients

AArch64 uses a [64-bit division](../src/interchange/reciprocal.rs)
to form a lower estimate s of 2^143/b. The [seed proof](narrow.rs)
bounds the sum of s and the rounded high word h using h·s ≤ 2^63.
This bounds the initial residual E = 2^143 − s·b and proves that the
wrapping low-word subtraction recovers all of E.

Let u = E mod 2^52 and v = (s·floor(E/2^52)) mod 2^62. The first
refinement gives a seed t satisfying

```text
2^114 · (2^172 − t·b) = E² + b·(s·u + 2^52·v).
```

The proof includes both truncations. It establishes 0 ≤ 2^172 − t·b
< 2^114, the same bound as the wide seed. The caller selects the seed
with a boolean, so the proof checks both paths regardless of host ISA.

The [shared divider](../src/interchange/reciprocal.rs) chooses
`k = 34` if `a < b` and 33 otherwise. Verus proves that the returned
`(q, r, k)` satisfies `a * 10^k = q * b + r`, `r < b` and
`10^33 <= q < 10^34`. This includes the shifts, both wrapping
subtractions and the final correction.

The [integer proof](newton.rs) starts with a lower reciprocal estimate
`s` and bounds `E = 2^172 - s*b` below 2^114. With `X = 2^108`,
`W = 2^128` and refined reciprocal `c`, the key identity is

```text
X * (W*X - c*b) = E^2 + b * (s*E mod X)
```

The right side is nonnegative and below 2^229. Truncating the dividend
and approximating the reciprocal each lose less than half a quotient
unit. The provisional quotient is therefore exact or one low.

The [composition harness](newton.rs) calls `Value::quotient` and
`full_division` on the same inputs. It checks the production
[`finish_division128`](../src/interchange/fast.rs) against the wide
rounding contract, including every status bit for either sign and all
eight modes. A nonzero remainder forces the wide quotient to retain at
least one extra decimal place. The proof derives its guard digits and
sticky bit from that remainder.

For exact division the [trimming proof](preferred.rs) tracks both value
and distance from the preferred exponent. Before testing a block of n
zeros, removing 2n places is impossible. After the test, removing n
places is impossible. Halving n from 32 through 1 therefore stops at the
preferred exponent or a nonzero last digit. Comparing both shifts shows
that the wide quotient must be exact at precisely the same exponent.
An exact shortcut returns directly from Emin through Etop inclusive.
An inexact shortcut uses Etiny through Etop exclusive. Outside those
ranges the proof checks deferral to the wide path.

### Division with shorter coefficients

The [shorter divider](../src/interchange/reciprocal.rs) uses a single
u128 division when the divisor has up to four digits. Even if normalization
requires another place, the dividend stays below 10^38. For longer
divisors, padding each operand to 34 digits allows reuse of the verified
wide-seed Newton step. For digit counts A and B and Newton shift s, the
original shift is k = s + B − A. The [cancellation proof](short_division.rs)
shows that the normalized remainder is exactly divisible by 10^(34−B).
Dividing by that factor restores the remainder for the original divisor.

Both paths prove the Euclidean identity, the 34-digit interval for the
quotient and the shift bounds. The harness passes the returned triple to
the same preferred-exponent and rounding comparison as the full divider.
This includes shifts zero and 67. Kani checks the [digit count](../src/proofs.rs)
against the [compact table](../src/bounded/compact.rs), whose entries
are checked in reverse at compile time. The connection between those
checks and the Verus input predicates is manual.

### Decoded decimal128 division

The [dispatch harness](dispatch.rs) calls the production
[dispatcher](../src/interchange/divide.rs) with either seed selector.
For decimal128 it proves a result is always returned. For two finite
nonzero words the result must satisfy the common rounding relation for
a guarded quotient of the original operands, including sign, quantum
and all status flags. The equal-coefficient shortcut has the Euclidean
witness (1, 0, 0). Both other branches supply their own quotient,
remainder and shift. The agreement theorem applies to the actual return
value. The extra wide quotient used to check a shortcut exists only in
the harness. A range deferral goes through the production guarded
quotient and rounding operations.

For decimal32, decimal64, decimal96 and decimal128 the shared classifier
handles signaling before quiet NaNs, preserves the selected payload
and sign, and checks infinities, division by zero, signed zero and
clamping against explicit field and mask specifications. Only two
finite nonzero operands can pass this classifier. The outer width test,
remaining smaller-format arithmetic and decimal256's separate dispatcher
are outside this theorem.

**Proof boundary.** Verus models the U512 limb accessors, zero test and
input digit count. Kani checks those operations against the actual Rust
implementation. The agreement of the two checkers' representations is
reviewed manually. The proofs do not cover general ruint arithmetic, the
BID/DPD decoding and re-encoding around this dispatcher, other
operations' shortcut selection and exceptional cases, Fixed256's separate
full-width FMA, or subsequent flag propagation.

[Transition tests](../src/interchange/tests.rs) exercise the real cuts and
compare raw words and masks with the arbitrary-precision context for both
signs and all modes. The [scale tests](../src/bounded/scaled.rs) exercise
the real conversion at u128 capacity and extreme exponents.

## Mathematical models

Lean 4.19.0 checks handwritten models. There is no Rust extraction or
machine-checked equivalence between these files and the implementation.

* [Bounded.lean](Bounded.lean) proves the decimal digit estimate and correction
  over all 512 possible leading-bit positions. For the decimal128 product
  cut it proves the 67/68-digit shortcuts and the bit-length correction
  for every 35–68 digit magnitude, including the final 1–34 cut bound.
  It shows that the quotient,
  exactness and midpoint relation for an even divisor depend on the discarded
  fraction only through whether it is zero. It proves the power-of-ten cutoff,
  the fixed division overflow threshold, a guard digit and capacity bound for
  scaled division through precision 84, and the subtraction borrow rule
  given the aligned operand bounds.
* [FixedWidths.lean](FixedWidths.lean) bounds the runtime scale retry
  even with a rounding increment. For Fixed256 it proves that products
  and sums of squares fit U512, and that root scaling
  fits U1024 and yields enough digits given the integer root inequalities.
* [Fused.lean](Fused.lean) lifts the representative fractions to any
  rational remainder. It also proves that shifting a nonzero coefficient
  by more than 77 places, or past U512 capacity, excludes any possible
  cancellation back into the signed 256-bit range.
* [Rounding.lean](Rounding.lean) proves nearest-even distance and parity, the
  sticky rule for an even divisor, monotonicity in the residual and an interval
  rule at a common quantum.

The distinction matters at shift 154. A U512 can hold 10^154, so a coefficient
of 5 × 10^153 is an exact tie there. Only at shift 155 is every coefficient
strictly below half. [Regression tests](../src/bounded.rs) exercise that boundary
and compare selected inputs at every shift from 1 through 154 to exact fractions.
A nonpositive shift with a sticky bit has no meaningful midpoint comparison.
Callers that round such a tail must retain at least one explicit guard digit.

## Remaining work in dependency order

1. Check the Rust U1024 division path, square root and remaining producers of tails.
2. Connect fixed-scale conversion to signed narrowing at every width. Check
   the choice of scale and retry logic in DotNetDecimal.
3. Compose the finite arithmetic paths, including fast paths and fused operations,
   with exceptional-value and whole-word encoding contracts. Extend the same
   approach to arbitrary precision and context handling.
4. For elementary functions, bound argument reduction, series tails and
   intermediate errors. The interval rule requires valid bounds and a way to
   refine ambiguous cases. Extra guard digits alone give no such guarantee.

[Decimal256.lean](Decimal256.lean) checks the finite BID field split,
DPD combination decoding, the base-1000 limb bounds and exact low-bin
split used to align 140-digit products. These are mathematical models.
The Rust tests also exercise raw encodings and compare arithmetic and
conditions with the arbitrary-precision context in all rounding modes.

[Interval.lean](Interval.lean) models decimal endpoints in a common integer
unit. Given outward scalar bounds at the corners, the theorems prove
enclosure of all interior sums, differences, products, fused multiply-adds
and quotients for strictly positive or strictly negative divisor intervals.
The quotient proof uses cross multiplication, so a recurring decimal
requires no exact representation. The model assumes the scalar rounding
contracts and does not verify the Rust dispatch or elementary functions.

### Two-product arithmetic

Fixed types add two products with `Value::products`. Verus checks that its
two calls to `Value::product` meet the input contract of the signed
alignment kernel. [DoubleProducts.lean](DoubleProducts.lean) checks the
separate Fixed256 model for capacity, combination of signed magnitudes and
comparison against zero. This model assumes correct limb multiplication and
sign decoding. The correspondence to Rust, special values, and the
allocating context are outside these proofs.

For 256-bit coefficients, the Lean model also checks the base-2^64 product
recurrence, nine-limb capacity and the four-digit reduction bound. It does not establish the correspondence of the
limb loops to the model. The wide differential test compares both signs of
the second product and all modes to unbounded arithmetic.

### Checked quotient and remainder

[IntegerDivision.lean](IntegerDivision.lean) proves a single shifted
subtraction step, reconstruction of quotient parity from the residue
modulo twice the divisor, the signed residual adjustment and magnitude
bounds. These are integer model lemmas. Loop induction for the production
code, modular exponentiation and output narrowing remain unverified.

### Finite slice reductions

[Means](Means.lean) checks signed radix carry, division of a prefix with
a nonzero tail, and bin capacity. [Weighted means](WeightedMeans.lean)
checks the residual identity and one-step correction given a lower
estimate within one unit. [Norms](Norms.lean) checks the square-root
digit recurrence, the bound from a maximal trial digit and preservation
of the floor root under a fractional tail. These are arithmetic models.
The correspondence to the Rust window traversal, quotient estimate
and digit selection loops remains open.

[ReductionWindow.lean](ReductionWindow.lean) models decimal256 storage
growth with `alloc`. It checks that clipping and centering retain the
union of the two ranges, copying preserves each bin's decimal weight,
and the alignment, count and rounding guard digits fit. The model assumes
successful memory reservation. The Rust tests compare adaptive storage
with dense arrays and exercise full-span merges on a 128 KiB stack.

## Large radian reduction

[TrigReduction.lean](TrigReduction.lean) checks integer models of the
[reducer](../src/math/phase.rs) and [rounding bounds](../src/math/trig.rs).
The square residual implies a linear bound after clearing denominators.
The restored error budget fits 32 reciprocal units. Given a valid enclosure,
agreement of the shifted endpoints fixes the entire quotient. Centering
preserves that value, keeps the residual within half a quadrant and wraps
the index modulo four. Further lemmas cover the split count, leaf products,
the 128-bit table window and tangent magnitude bounds.

The Chudnovsky and Machin identities, alternating tail estimate, analytic
series error estimates, big integer implementation and Rust translation
remain outside the Lean model. The release regression checks the maximum
finite argument on a 256 KiB thread stack against MPFR reference digits.

### Packed reciprocal windows

[TrigWindow.lean](TrigWindow.lean) checks the 19-digit alignment and
Horner step, capacity of the U1024 products including leading overlap,
coverage at the maximum adjusted exponent and removal of whole turns.
The strict remainder test for the BigUint retry preserves the floor for
every missing tail within its enclosure. These integer models assume the
packed digits and the Rust implementation of the operations are correct.

[The generator](../tools/turns.py) computes directed MPFR bounds on the
entire scaled reciprocal and requires identical integer parts before
writing little-endian words. CI regenerates the file and compares every
byte. Tests compare all 19 alignments to the small table and the original
binary splitting reducer. MPFR and the transcendental series remain
outside the Lean proofs.

### Batch traversal

[Batch.lean](Batch.lean) treats scalar results as arbitrary successes or
errors. It proves length rejection, complete success and preservation of
the old suffix starting at the first error, with its exact index. This is
a traversal model. Rust regression tests check the connection to the
slice loop, scalar results and per-row IEEE flags.

[BatchFormat.lean](BatchFormat.lean) models each rendered field as bytes.
It checks prefix replacement, preservation of a short destination, offset
bounds and recovery of any field using consecutive offsets. Rendering
itself remains the scalar Rust formatter.

### Centered statistics

[Moments.lean](Moments.lean) checks translation invariance, expansion of
the centered numerator over blocks, the paired integer divisions and
their exactness test, and the digit capacity bounds. The model assumes
exact input coefficients. Rust tests compare against an independent sum
of pairwise differences and exercise both compact and windowed paths.

The standard-deviation lemmas bound the prefix remaining after two count
divisions and characterize the floor root and the division and root
remainders. [Norms.lean](Norms.lean) covers the shared root digit step.

The streaming model proves associativity, commutativity and equivalence
to concatenating the observations. It bounds each signed slot after a
count-checked merge and the space for a single aligned product. Position
lookup, transactional failure and Rust decoding are covered by tests.
