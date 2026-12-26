# Choose a number type

| What do you need? | Start with | What it represents |
| --- | --- | --- |
| A unit, such as a cent or a millisecond | `Fixed64<2>` or `Fixed64<3>` | A fixed number of decimal places |
| A database column's precision and scale | `Numeric<12, 2>` | At most 12 digits, two after the point |
| A scale carried by each input | `Scaled128`, `Compact64` or `DotNetDecimal` | A per-value scale, with a .NET layout for `DotNetDecimal` |
| A count of significant digits | `d64` or `d128` | 16 or 34 digits of decimal floating-point precision |
| A wire encoding | `Bid64` or `Dpd64` | Binary integer or densely packed decimal bits |
| An exact ratio, such as one third | `Rational64` | A reduced fraction as long as both components fit |
| Precision selected at runtime | `Decimal` with `Context` | Input digits and a separate policy for arithmetic, with `alloc` |

The [type reference](../../SUPPORT.md#numeric-types) lists widths and limits.
For bounds on a result, see [intervals and balls](../../SUPPORT.md#closed-intervals).
For derivatives, complex arithmetic and ordered keys, see
[composite types](../../SUPPORT.md#composite-types).

## Worked examples

- [Split a bill](allocation.md) into whole cents without losing the remainder.
- [Choose where to round](rounding.md) and check whether a result is exact.
- [Set precision at runtime](precision.md) with a decimal context.
