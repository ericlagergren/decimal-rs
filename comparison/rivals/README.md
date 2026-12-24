# Other Rust decimal crates

Median nanoseconds per operation at `4bdd56c`. Rust 1.97.0, default release
profile, pinned to one CPU of a shared Intel Xeon virtual machine at 2.3 GHz,
23 December 2026.

decimax 0.3.0, primitive_fixed_point_decimal 1.7.0, decimal-scaled 0.5.1,
fixed-num 0.2.0 and rust_decimal 1.43.0.

## Method

Every library gets the same 8,192 operand pairs. Rows are shuffled in each of
25 rounds, and the tables give the median of three processes. Additions near
1 ns are close to the cost of the loop, so treat them as equal. Construction is
outside the clock. Formatting writes into a reused string.

A group name gives the type and its scale: `fixed64 s2` has two places, and
`numeric 38,19` has 38 digits with 19 places. `scale/value` types store a scale
with every value.

| Input | Operands |
|---|---|
| short | 3 to 7 digits, two places, positive |
| mixed | 3 to 7 digits, 0 to 6 places, random signs |
| wide, 64-bit types | 10 to 18 digits at a fixed scale, otherwise 16 |
| wide, 128-bit types | 19 to 37 digits at a fixed scale, otherwise 28 |
| wide, 256-bit types | 19 to 37 digits |

`judge.py` compares 3,000 results per row with exact fractions, or mpmath for
the maths functions. Every result is within half a unit in the last place,
except that fixed-num truncates products and quotients.

## Differences to keep in mind

- decimax has no NaN, infinity or status flags. It stores at most 31 places
  and always rounds half up.
- Fixed-scale results round half up here, because primitive_fixed_point_decimal
  has no half-even mode.
- decimal-scaled's `checked_mul` truncates while `*` rounds. The benchmark uses
  `mul_with`, which rounds and panics on overflow.
- Compact64 returned an error for 58% of wide additions and decimax Dec32 for
  22% of multiplications, because the result did not fit. Those calls are timed.
- `--profile lto` measures with fat LTO, which helps the crates that are not
  inlined across the crate boundary.

## Results

### fixed128 s19, short

| | add | mul | div | parse | format |
|---|---:|---:|---:|---:|---:|
| decimal-rs Fixed128 | 1.1 | 34.6 | 41.6 | 33.5 | 38.7 |
| decimal-scaled D38 | 1.6 | 16.0 | 255.1 | 68.4 | 109.6 |
| fixed-num Dec19x19 | 1.2 | 10.7 | 28.7 | 200.6 | 124.4 |
| primitive_fpdec i128 | 1.2 | 13.2 | 29.5 | 31.4 | 119.5 |

### fixed128 s19, wide

| | add | mul | div | parse | format |
|---|---:|---:|---:|---:|---:|
| decimal-rs Fixed128 | 1.1 | 42.3 | 48.8 | 44.0 | 46.8 |
| decimal-scaled D38 | 1.6 | 23.0 | 303.6 | 89.1 | 121.7 |
| fixed-num Dec19x19 | 1.2 | 10.6 | 30.8 | 202.1 | 161.4 |
| primitive_fpdec i128 | 1.2 | 13.2 | 37.4 | 38.5 | 60.7 |

### fixed128 s2, short

| | add | mul | div |
|---|---:|---:|---:|
| decimal-rs Fixed128 | 1.1 | 5.1 | 12.3 |
| decimal-scaled D38 | 1.6 | 16.4 | 14.3 |
| primitive_fpdec i128 | 1.2 | 5.5 | 7.3 |

### fixed256 s18, wide

| | add | mul | div |
|---|---:|---:|---:|
| decimal-rs Fixed256 | 5.8 | 64.1 | 440.2 |
| decimal-scaled D76 | 6.2 | 35.2 | 64.2 |

### fixed32 s4, any

| | add | mul | div |
|---|---:|---:|---:|
| decimal-rs Fixed32 | 1.0 | 2.1 | 3.7 |
| primitive_fpdec i32 | 0.6 | 4.6 | 7.4 |

### fixed64 s2, short

| | add | mul | div | parse | format |
|---|---:|---:|---:|---:|---:|
| decimal-rs Fixed64 | 0.9 | 3.4 | 3.9 | 25.5 | 33.0 |
| decimal-scaled D18 | 0.9 | 3.4 | 7.7 | 23.7 | 69.3 |
| primitive_fpdec i64 | 0.6 | 1.6 | 4.8 | 18.5 | 24.6 |

### fixed64 s8, wide

| | add | mul | div | parse | format |
|---|---:|---:|---:|---:|---:|
| decimal-rs Fixed64 | 0.9 | 3.5 | 3.9 | 30.1 | 39.4 |
| decimal-scaled D18 | 0.9 | 4.5 | 9.3 | 36.9 | 79.8 |
| primitive_fpdec i64 | 0.6 | 4.2 | 12.9 | 24.9 | 31.9 |

### fixed96 s9, wide

| | add | mul | div |
|---|---:|---:|---:|
| decimal-rs Fixed96 | 1.8 | 8.6 | 18.5 |

### maths fixed128 s19, 0.001-10

| | exp | ln | sin | sqrt |
|---|---:|---:|---:|---:|
| decimal-rs Fixed128 | 207.9 | 190.1 | 217.1 | 63.4 |
| decimal-scaled D38 | 4295.9 | 4884.4 | 3694.4 | 132.7 |

### numeric 18,2, short

| | add | mul | div |
|---|---:|---:|---:|
| decimal-rs Numeric | 1.1 | 3.3 | 11.4 |

### numeric 38,19, wide

| | add | mul | div |
|---|---:|---:|---:|
| decimal-rs Numeric | 1.7 | 47.2 | 47.9 |

### numeric 76,18, wide

| | add | mul | div |
|---|---:|---:|---:|
| decimal-rs Numeric | 14.2 | 67.3 | 123.7 |

### numeric 9,4, any

| | add | mul | div |
|---|---:|---:|---:|
| decimal-rs Numeric | 1.0 | 2.4 | 15.8 |

### scale/value 128, mixed

| | add | mul | div | cmp | parse | format |
|---|---:|---:|---:|---:|---:|---:|
| decimal-rs Bid128 | 15.2 | 7.3 | 41.1 | 23.8 | 31.0 | 44.6 |
| decimal-rs DotNetDecimal | 11.9 | 6.7 | 101.1 | 13.0 | 44.9 | 43.5 |
| decimal-rs Scaled128 | 7.7 | 8.5 | 115.4 | 6.8 | 44.7 | 45.2 |
| decimax Dec128 | 10.2 | 2.6 | 31.3 | 6.7 | 28.3 | 43.6 |
| rust_decimal | 16.0 | 7.5 | 43.2 | 10.8 | 22.7 | 53.5 |

### scale/value 128, short

| | add | mul | div | cmp | parse | format |
|---|---:|---:|---:|---:|---:|---:|
| decimal-rs Bid128 | 8.0 | 7.0 | 41.3 | 14.9 | 21.1 | 35.6 |
| decimal-rs DotNetDecimal | 7.6 | 6.7 | 91.4 | 3.0 | 33.6 | 34.8 |
| decimal-rs Scaled128 | 6.0 | 8.5 | 111.6 | 3.4 | 33.1 | 35.8 |
| decimax Dec128 | 1.6 | 2.6 | 31.3 | 1.6 | 19.9 | 31.7 |
| rust_decimal | 8.4 | 7.5 | 42.4 | 4.0 | 15.3 | 42.3 |

### scale/value 128, wide

| | add | mul | div | cmp | parse | format |
|---|---:|---:|---:|---:|---:|---:|
| decimal-rs Bid128 | 15.2 | 21.1 | 41.9 | 23.8 | 32.5 | 39.2 |
| decimal-rs DotNetDecimal | 73.1 | 56.4 | 125.8 | 12.4 | 44.9 | 36.7 |
| decimal-rs Scaled128 | 7.7 | 66.8 | 132.5 | 6.8 | 44.3 | 38.9 |
| decimax Dec128 | 9.9 | 16.1 | 69.0 | 6.7 | 47.3 | 81.7 |
| rust_decimal | 39.6 | 87.9 | 81.3 | 12.1 | 40.5 | 119.9 |

### scale/value 32, any

| | add | mul | div | cmp | parse | format |
|---|---:|---:|---:|---:|---:|---:|
| decimal-rs Bid32 | 14.0 | 9.0 | 25.4 | 4.0 | 29.2 | 40.3 |
| decimax Dec32 | 9.3 | 8.3 | 16.7 | 3.9 | 24.8 | 33.5 |

### scale/value 64, mixed

| | add | mul | div | cmp | parse | format |
|---|---:|---:|---:|---:|---:|---:|
| decimal-rs Bid64 | 11.5 | 3.7 | 25.7 | 3.6 | 31.1 | 43.3 |
| decimal-rs Compact64 | 6.4 | 6.2 | 119.9 | 6.7 | 44.7 | 42.1 |
| decimax Dec64 | 8.0 | 2.1 | 14.3 | 3.5 | 26.4 | 34.7 |

### scale/value 64, short

| | add | mul | div | cmp | parse | format |
|---|---:|---:|---:|---:|---:|---:|
| decimal-rs Bid64 | 4.9 | 3.7 | 25.5 | 3.5 | 20.9 | 33.9 |
| decimal-rs Compact64 | 1.7 | 6.2 | 117.4 | 2.0 | 32.3 | 33.3 |
| decimax Dec64 | 1.3 | 2.1 | 16.0 | 1.2 | 17.9 | 23.5 |

### scale/value 64, wide

| | add | mul | div | cmp | parse | format |
|---|---:|---:|---:|---:|---:|---:|
| decimal-rs Bid64 | 16.9 | 8.9 | 23.6 | 4.6 | 28.9 | 32.4 |
| decimal-rs Compact64 | 49.5 | 46.4 | 118.7 | 6.7 | 40.4 | 30.8 |
| decimax Dec64 | 10.3 | 5.9 | 14.1 | 3.6 | 28.3 | 38.2 |

## Run it

```sh
cargo build --release
./target/release/rival-comparison check 3000 > check.tsv
python3 judge.py check.tsv
for i in 1 2 3; do taskset -c 1 ./target/release/rival-comparison bench 25 "" $i > run$i.tsv; done
python3 report.py run*.tsv
```

`judge.py` needs mpmath.
