# Rust decimal libraries on matched inputs

The [standalone client](src/main.rs) compares numkit with decimax 0.3.0,
primitive_fixed_point_decimal 1.7.0, decimal-scaled 0.5.1, fixed-num
0.2.0 and rust_decimal 1.43.0. The tables record median ns/op at `4bdd56c`
on 23 December 2026. The run used Rust 1.97.0 and release defaults on
one pinned CPU of a shared 2.3 GHz Intel Xeon VM.

## Run the comparison

From `crates/comparison/rivals/` with Python and mpmath installed, choose an
available CPU. [judge.py](judge.py) compares 3,000 results per row with
exact fractions or mpmath. [report.py](report.py) combines the three runs.

```sh
cargo build --release
./target/release/rival-comparison check 3000 > check.tsv
python3 judge.py check.tsv
for i in 1 2 3; do taskset -c 1 ./target/release/rival-comparison bench 25 "" $i > run$i.tsv; done
python3 report.py run*.tsv
```

## Match the workload

Each library gets 8,192 operand pairs. Rows shuffle across 25 rounds.
The report takes medians within each process and across processes. Timers
exclude construction. Formatting reuses a string. Treat differences around
the 1 ns loop cost cautiously. For fat LTO use `--profile lto`.

`fixed64 s2` has two places and `numeric 38,19` has 38 significant digits
and 19 places. A `scale/value` group carries the scale in each operand.

| Input | Operands |
|---|---|
| short | 3 to 7 digits, two places, positive |
| mixed | 3 to 7 digits, 0 to 6 places, random signs |
| wide, 64-bit types | 10 to 18 digits at a fixed scale, otherwise 16 |
| wide, 128-bit types | 19 to 37 digits at a fixed scale, otherwise 28 |
| wide, 256-bit types | 19 to 37 digits |

## Check semantics before comparing times

The recorded results lie within half a last-place unit except for
fixed-num products and quotients, which truncate. Fixed-scale tests use
half-up for compatibility with primitive_fixed_point_decimal. decimax
always rounds half up, supports at most 31 places and has no special
values or flags. decimal-scaled uses `mul_with` for rounded multiplication
with panic on overflow. Its `checked_mul` truncates.

Timings include failed operations. In the reported workloads, 58% of
wide Compact64 additions and 22% of decimax Dec32 products exceeded range.

## Results

### fixed128 s19, short

| | add | mul | div | parse | format |
|---|---:|---:|---:|---:|---:|
| numkit Fixed128 | 1.1 | 34.6 | 41.6 | 33.5 | 38.7 |
| decimal-scaled D38 | 1.6 | 16.0 | 255.1 | 68.4 | 109.6 |
| fixed-num Dec19x19 | 1.2 | 10.7 | 28.7 | 200.6 | 124.4 |
| primitive_fpdec i128 | 1.2 | 13.2 | 29.5 | 31.4 | 119.5 |

### fixed128 s19, wide

| | add | mul | div | parse | format |
|---|---:|---:|---:|---:|---:|
| numkit Fixed128 | 1.1 | 42.3 | 48.8 | 44.0 | 46.8 |
| decimal-scaled D38 | 1.6 | 23.0 | 303.6 | 89.1 | 121.7 |
| fixed-num Dec19x19 | 1.2 | 10.6 | 30.8 | 202.1 | 161.4 |
| primitive_fpdec i128 | 1.2 | 13.2 | 37.4 | 38.5 | 60.7 |

### fixed128 s2, short

| | add | mul | div |
|---|---:|---:|---:|
| numkit Fixed128 | 1.1 | 5.1 | 12.3 |
| decimal-scaled D38 | 1.6 | 16.4 | 14.3 |
| primitive_fpdec i128 | 1.2 | 5.5 | 7.3 |

### fixed256 s18, wide

| | add | mul | div |
|---|---:|---:|---:|
| numkit Fixed256 | 5.8 | 64.1 | 440.2 |
| decimal-scaled D76 | 6.2 | 35.2 | 64.2 |

### fixed32 s4, any

| | add | mul | div |
|---|---:|---:|---:|
| numkit Fixed32 | 1.0 | 2.1 | 3.7 |
| primitive_fpdec i32 | 0.6 | 4.6 | 7.4 |

### fixed64 s2, short

| | add | mul | div | parse | format |
|---|---:|---:|---:|---:|---:|
| numkit Fixed64 | 0.9 | 3.4 | 3.9 | 25.5 | 33.0 |
| decimal-scaled D18 | 0.9 | 3.4 | 7.7 | 23.7 | 69.3 |
| primitive_fpdec i64 | 0.6 | 1.6 | 4.8 | 18.5 | 24.6 |

### fixed64 s8, wide

| | add | mul | div | parse | format |
|---|---:|---:|---:|---:|---:|
| numkit Fixed64 | 0.9 | 3.5 | 3.9 | 30.1 | 39.4 |
| decimal-scaled D18 | 0.9 | 4.5 | 9.3 | 36.9 | 79.8 |
| primitive_fpdec i64 | 0.6 | 4.2 | 12.9 | 24.9 | 31.9 |

### fixed96 s9, wide

| | add | mul | div |
|---|---:|---:|---:|
| numkit Fixed96 | 1.8 | 8.6 | 18.5 |

### maths fixed128 s19, 0.001-10

| | exp | ln | sin | sqrt |
|---|---:|---:|---:|---:|
| numkit Fixed128 | 207.9 | 190.1 | 217.1 | 63.4 |
| decimal-scaled D38 | 4295.9 | 4884.4 | 3694.4 | 132.7 |

### numeric 18,2, short

| | add | mul | div |
|---|---:|---:|---:|
| numkit Numeric | 1.1 | 3.3 | 11.4 |

### numeric 38,19, wide

| | add | mul | div |
|---|---:|---:|---:|
| numkit Numeric | 1.7 | 47.2 | 47.9 |

### numeric 76,18, wide

| | add | mul | div |
|---|---:|---:|---:|
| numkit Numeric | 14.2 | 67.3 | 123.7 |

### numeric 9,4, any

| | add | mul | div |
|---|---:|---:|---:|
| numkit Numeric | 1.0 | 2.4 | 15.8 |

### scale/value 128, mixed

| | add | mul | div | cmp | parse | format |
|---|---:|---:|---:|---:|---:|---:|
| numkit Bid128 | 15.2 | 7.3 | 41.1 | 23.8 | 31.0 | 44.6 |
| numkit DotNetDecimal | 11.9 | 6.7 | 101.1 | 13.0 | 44.9 | 43.5 |
| numkit Scaled128 | 7.7 | 8.5 | 115.4 | 6.8 | 44.7 | 45.2 |
| decimax Dec128 | 10.2 | 2.6 | 31.3 | 6.7 | 28.3 | 43.6 |
| rust_decimal | 16.0 | 7.5 | 43.2 | 10.8 | 22.7 | 53.5 |

### scale/value 128, short

| | add | mul | div | cmp | parse | format |
|---|---:|---:|---:|---:|---:|---:|
| numkit Bid128 | 8.0 | 7.0 | 41.3 | 14.9 | 21.1 | 35.6 |
| numkit DotNetDecimal | 7.6 | 6.7 | 91.4 | 3.0 | 33.6 | 34.8 |
| numkit Scaled128 | 6.0 | 8.5 | 111.6 | 3.4 | 33.1 | 35.8 |
| decimax Dec128 | 1.6 | 2.6 | 31.3 | 1.6 | 19.9 | 31.7 |
| rust_decimal | 8.4 | 7.5 | 42.4 | 4.0 | 15.3 | 42.3 |

### scale/value 128, wide

| | add | mul | div | cmp | parse | format |
|---|---:|---:|---:|---:|---:|---:|
| numkit Bid128 | 15.2 | 21.1 | 41.9 | 23.8 | 32.5 | 39.2 |
| numkit DotNetDecimal | 73.1 | 56.4 | 125.8 | 12.4 | 44.9 | 36.7 |
| numkit Scaled128 | 7.7 | 66.8 | 132.5 | 6.8 | 44.3 | 38.9 |
| decimax Dec128 | 9.9 | 16.1 | 69.0 | 6.7 | 47.3 | 81.7 |
| rust_decimal | 39.6 | 87.9 | 81.3 | 12.1 | 40.5 | 119.9 |

### scale/value 32, any

| | add | mul | div | cmp | parse | format |
|---|---:|---:|---:|---:|---:|---:|
| numkit Bid32 | 14.0 | 9.0 | 25.4 | 4.0 | 29.2 | 40.3 |
| decimax Dec32 | 9.3 | 8.3 | 16.7 | 3.9 | 24.8 | 33.5 |

### scale/value 64, mixed

| | add | mul | div | cmp | parse | format |
|---|---:|---:|---:|---:|---:|---:|
| numkit Bid64 | 11.5 | 3.7 | 25.7 | 3.6 | 31.1 | 43.3 |
| numkit Compact64 | 6.4 | 6.2 | 119.9 | 6.7 | 44.7 | 42.1 |
| decimax Dec64 | 8.0 | 2.1 | 14.3 | 3.5 | 26.4 | 34.7 |

### scale/value 64, short

| | add | mul | div | cmp | parse | format |
|---|---:|---:|---:|---:|---:|---:|
| numkit Bid64 | 4.9 | 3.7 | 25.5 | 3.5 | 20.9 | 33.9 |
| numkit Compact64 | 1.7 | 6.2 | 117.4 | 2.0 | 32.3 | 33.3 |
| decimax Dec64 | 1.3 | 2.1 | 16.0 | 1.2 | 17.9 | 23.5 |

### scale/value 64, wide

| | add | mul | div | cmp | parse | format |
|---|---:|---:|---:|---:|---:|---:|
| numkit Bid64 | 16.9 | 8.9 | 23.6 | 4.6 | 28.9 | 32.4 |
| numkit Compact64 | 49.5 | 46.4 | 118.7 | 6.7 | 40.4 | 30.8 |
| decimax Dec64 | 10.3 | 5.9 | 14.1 | 3.6 | 28.3 | 38.2 |
