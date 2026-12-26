# Set precision at runtime

To use `Decimal`, `Context` and `Rational`, enable `alloc` in your dependency
entry. This works in `no_std` programs with an allocator. The `std` feature
includes `alloc`.

```toml
numkit = { git = "https://github.com/ericlagergren/numkit", features = ["alloc"] }
```

A context controls how many significant digits to keep in each result.
Here the division produces a repeating decimal, so the context records
that the result is inexact.

```rust
use numkit::{Context, Decimal, Status};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut cx = Context::new(6)?;
    let amount: Decimal = "10.00".parse()?;
    let share = cx.div(&amount, &Decimal::from(3));
    assert_eq!(share.to_string(), "3.33333");
    assert!(cx.status().contains(Status::INEXACT));
    Ok(())
}
```

Without a context, `Decimal` division uses 16 significant digits.
Exact operations such as `+` can expand large exponent gaps into millions
of digits. [Set limits on untrusted inputs](../../SUPPORT.md#arbitrary-precision-and-context).
