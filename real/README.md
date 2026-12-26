# decimal-real

Experimental lazy real arithmetic for Rust with `alloc`. Each successful
`enclose(digits)` returns an inclusive `Interval<Decimal>` of width at most
`10^(-digits)`. The bound is absolute. For instance, five places on √2 gives
[1.41421, 1.41422]. Request more digits from the same expression to refine it.

```rust
use decimal_real::Real;

let x = Real::from(2).sqrt();
assert_eq!(x.enclose(5)?.to_string(), "[1.41421, 1.41422]");
let fine = x.enclose(100)?;
# Ok::<(), decimal_real::RealError>(())
```

Build expressions from integers (`i32`), finite decimals (`try_from`),
rationals, quadratic surds, π or e. Arithmetic, square root, exponential,
natural logarithm, sine and cosine are lazy. Clones share subexpressions.
Each evaluation pass computes every shared node once, rounding bounds outward.
Series use explicit remainder bounds. See [series.rs](src/series.rs).

## Limits

- The evaluator doubles working precision as needed up to 4096 significant
  digits by default. Use `enclose_with_limit` to change the budget.
- A proven domain error gives `Domain`. A denominator whose bounds still
  straddle zero, or an enclosure still too wide, gives `Unresolved` when
  the precision budget runs out. Correlated terms can cause this even if
  the exact result exists. There is no general equality or ordering test.
- Expressions allow 256 nested operations. Exponential and trigonometric
  arguments must reduce to absolute value at most 1/2 in 32 halvings.
  Logarithms allow 64 square roots for reduction. Exceeding implementation
  limits can return `Limit`. Decimal arithmetic errors propagate separately.

Run `cargo test --locked -p decimal-real` from the workspace root.
