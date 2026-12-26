# Split a bill in whole cents

Three people splitting a $10 bill would each owe $3.33 plus a third of
a cent. Use `allocate_into` with equal weights to distribute all 1,000
cents in a single operation.

```rust
use numkit::{ConversionError, Fixed64};

type Cents = Fixed64<2>;

fn main() -> Result<(), ConversionError> {
    let bill: Cents = "10.00".parse()?;
    let mut shares = [Cents::ZERO; 3];
    bill.allocate_into(&[1u32, 1, 1], &mut shares)?;

    assert_eq!(shares.map(Cents::raw), [334, 333, 333]);
    let paid = shares[0].checked_add(shares[1])?.checked_add(shares[2])?;
    assert_eq!(paid, bill);
    Ok(())
}
```

The largest remainder gets the extra cent. All three remainders are equal,
so the first person pays $3.34 and the other two pay $3.33 each.
The final assertion checks that the shares add up to the original bill.

The `2` in `Fixed64<2>` counts decimal places. `raw()` returns the integer
number of cents. Parsing `"10.001"` into this type returns
`ConversionError::Inexact`. Use `parse_round` with an explicit rounding mode
when you want to accept fractions of a cent.

See [dividing an amount](../../SUPPORT.md#dividing-an-amount) for unequal weights.
