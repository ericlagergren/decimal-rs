# numkit-real

Use this experimental workspace crate when you need a guaranteed interval
around a real expression and may want to refine it later. It depends on
[`numkit`](../../README.md) with `alloc` and works in `no_std` programs.

From the workspace root, run `cargo test --locked -p numkit-real`.
The package name uses a hyphen. Import it in Rust as `numkit_real`.

```rust
use numkit_real::{Real, RealError};

fn main() -> Result<(), RealError> {
    let side = Real::from(2).sqrt();
    let perimeter = Real::from(4) * side;
    assert_eq!(perimeter.enclose(3)?.to_string(), "[5.656, 5.657]");
    let finer = perimeter.enclose(30)?;
    assert!(!finer.is_singleton());
    Ok(())
}
```

## Read the result

`enclose(3)` promises an inclusive interval of absolute width at most
0.001. A large magnitude may need many more than three significant digits.
The evaluator prefers the requested grid when it can fit the result there.
It may return a singleton or endpoints with extra digits.

Build [expressions](src/lib.rs) from `i32`, `Rational`, `QuadraticSurd`,
finite `Decimal` via `try_from`, `Real::pi()` or `Real::e()`. Arithmetic,
`sqrt`, `exp`, `ln`, `sin` and `cos` defer evaluation. Angles use radians.
Clones share work during each evaluation pass. The [series](src/series.rs)
bound their remainders and arithmetic rounds endpoints outward.

## Handle an unsuccessful evaluation

| `RealError` | What to check |
| --- | --- |
| `Domain` | The evaluator established an invalid input, such as a negative square root. |
| `Unresolved` | The last interval was too wide or a domain test remained inconclusive. A denominator may still straddle zero. |
| `Limit` | Check precision arguments, depth and argument reduction. |
| `Arithmetic` | Inspect the underlying `ConversionError`. |

`enclose_with_limit(digits, limit)` sets a working budget in significant
digits. Precision doubles as needed up to that limit, 4,096 by default.
Repeated variables can widen the bounds even with shared evaluation.
A larger budget can help, but the evaluator cannot decide general equality.

Expressions allow 256 nested operations. Exponential and trigonometric
reduction must reach magnitude at most 1/2 in 32 halvings. Logarithm
reduction permits 64 square roots.
