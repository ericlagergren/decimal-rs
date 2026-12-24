# Elementary functions

These measurements compare
[18d57f4](https://github.com/ericlagergren/decimal-rs/commit/18d57f4)
with the word kernels and the binary workspace. Both builds used Rust 1.97.0,
Cargo's release profile and the `alloc` feature on a shared two-CPU x86-64
virtual machine (Intel Xeon, 2.6 GHz). Each operation cycled through 64
pseudorandom operands of full precision, four beyond decimal256. Binaries
alternated for three rounds, and the tables give the fastest. Sizes of 10,000
digits and above ran one to three times. Other load on the host can still shift
results by several percent, and more at the largest sizes.

## Method

Every function first runs on 128, 192 or 320-bit binary fractions, chosen
by the destination precision. Small tables reduce the argument and a short
Taylor series finishes it, following [Johansson](https://arxiv.org/abs/1410.7176).
Each value carries an error bound. The result is accepted only if the whole
interval rounds to one decimal value, and otherwise the previous 128-place
evaluation decides. An exact IEEE result always takes the second path.

Contexts above 70 digits use binary fixed point with rectangular splitting.
Logarithms and arctangents invert the exponential and sine by a third-order
Newton iteration that starts from the 320-bit kernel. A result whose guard digits
do not settle the rounding is evaluated again with at least twice the precision.

The tables occupy 28 KiB, and `alloc` adds 13 KiB for ln(2), ln(10) and pi
to 10,200 digits. A stripped program that calls `exp` and `ln` grew by 76 KB.

## Fixed-width types

Time per call before and after, with the speedup.

| Operation | Bid32 | Bid64 | Bid128 | Bid256 |
|---|---:|---:|---:|---:|
| exp | 8.4 µs → 100 ns, 84× | 8.3 µs → 105 ns, 79× | 8.4 µs → 173 ns, 49× | 8.3 µs → 384 ns, 22× |
| exp2 | 8.9 µs → 100 ns, 89× | 8.8 µs → 106 ns, 83× | 9.0 µs → 172 ns, 53× | 9.2 µs → 381 ns, 24× |
| exp_m1 | 8.5 µs → 107 ns, 79× | 8.5 µs → 112 ns, 76× | 8.6 µs → 182 ns, 47× | 8.5 µs → 399 ns, 21× |
| ln | 17.4 µs → 98 ns, 177× | 16.4 µs → 104 ns, 158× | 17.0 µs → 149 ns, 115× | 16.3 µs → 304 ns, 54× |
| ln_1p | 14.2 µs → 102 ns, 140× | 12.9 µs → 106 ns, 122× | 13.4 µs → 159 ns, 84× | 13.2 µs → 314 ns, 42× |
| log2 | 18.0 µs → 102 ns, 177× | 16.6 µs → 106 ns, 157× | 17.5 µs → 154 ns, 113× | 17.3 µs → 310 ns, 56× |
| log10 | 18.1 µs → 102 ns, 178× | 17.4 µs → 105 ns, 166× | 17.6 µs → 155 ns, 114× | 17.0 µs → 311 ns, 55× |
| pow | 25.9 µs → 156 ns, 166× | 25.0 µs → 154 ns, 162× | 25.5 µs → 268 ns, 95× | 25.2 µs → 612 ns, 41× |
| sin | 120 ns → 115 ns, 1.0× | 137 ns → 129 ns, 1.1× | 13.1 µs → 183 ns, 72× | 12.8 µs → 447 ns, 29× |
| tan | 172 ns → 170 ns, 1.0× | 184 ns → 183 ns, 1.0× | 14.0 µs → 224 ns, 62× | 13.6 µs → 572 ns, 24× |
| sin_pi | 13.5 µs → 124 ns, 109× | 12.9 µs → 128 ns, 100× | 13.4 µs → 234 ns, 57× | 13.2 µs → 504 ns, 26× |
| asin | 19.8 µs → 261 ns, 76× | 19.8 µs → 260 ns, 76× | 20.5 µs → 382 ns, 54× | 20.2 µs → 667 ns, 30× |
| acos | 19.8 µs → 255 ns, 78× | 19.6 µs → 258 ns, 76× | 20.2 µs → 373 ns, 54× | 20.0 µs → 663 ns, 30× |
| atan | 17.6 µs → 150 ns, 117× | 17.5 µs → 154 ns, 113× | 17.4 µs → 243 ns, 72× | 17.2 µs → 459 ns, 38× |
| atan2 | 17.0 µs → 147 ns, 116× | 16.7 µs → 148 ns, 113× | 16.9 µs → 228 ns, 74× | 17.1 µs → 450 ns, 38× |
| sinh | 9.5 µs → 128 ns, 74× | 9.2 µs → 133 ns, 69× | 9.3 µs → 228 ns, 41× | 9.2 µs → 513 ns, 18× |
| tanh | 9.9 µs → 151 ns, 66× | 10.3 µs → 154 ns, 67× | 10.0 µs → 258 ns, 39× | 9.9 µs → 630 ns, 16× |
| asinh | 18.7 µs → 175 ns, 107× | 16.5 µs → 179 ns, 92× | 17.7 µs → 254 ns, 70× | 16.1 µs → 485 ns, 33× |
| acosh | 20.5 µs → 221 ns, 93× | 20.6 µs → 221 ns, 93× | 20.4 µs → 309 ns, 66× | 21.3 µs → 555 ns, 38× |
| atanh | 23.8 µs → 161 ns, 148× | 22.1 µs → 156 ns, 142× | 23.5 µs → 234 ns, 100× | 25.3 µs → 483 ns, 52× |

Decimal32 and decimal64 sine, cosine and tangent already had a narrow kernel and
still use it. Addition, multiplication, division and `sqrt` did not change.

| Fixed128<18> | Before | After | Speedup |
|---|---:|---:|---:|
| exp | 9.0 µs | 270 ns | 33× |
| ln | 17.5 µs | 243 ns | 72× |
| sin | 14.9 µs | 288 ns | 52× |
| atan | 18.2 µs | 325 ns | 56× |

## Decimal and Context

| Digits | exp | ln | sin | atan | pow |
|---:|---:|---:|---:|---:|---:|
| 16 | 29.1 µs → 113 ns, 258× | 65.0 µs → 124 ns, 523× | 33.8 µs → 144 ns, 235× | 54.2 µs → 177 ns, 307× | 73.8 µs → 224 ns, 329× |
| 50 | 52.5 µs → 464 ns, 113× | 97.8 µs → 617 ns, 158× | 76.5 µs → 863 ns, 89× | 100.8 µs → 856 ns, 118× | 113.7 µs → 1.5 µs, 74× |
| 100 | 63.3 µs → 10.7 µs, 5.9× | 314.5 µs → 13.2 µs, 24× | 240.7 µs → 13.6 µs, 18× | 322.0 µs → 14.7 µs, 22× | 354.7 µs → 24.7 µs, 14× |
| 1,000 | 3.2 ms → 166.5 µs, 19× | 24.4 ms → 184.3 µs, 132× | 29.6 ms → 139.0 µs, 213× | 32.1 ms → 192.1 µs, 167× | 27.2 ms → 342.7 µs, 80× |
| 10,000 | 182.2 ms → 11.0 ms, 17× | 721.1 ms → 14.0 ms, 52× | 10.39 s → 9.7 ms, 1072× | 8.10 s → 11.4 ms, 710× | 1.33 s → 22.5 ms, 59× |

| Digits | add | mul | div | sqrt |
|---:|---:|---:|---:|---:|
| 16 | 30 ns → 31 ns, 1.0× | 64 ns → 67 ns, 1.0× | 125 ns → 128 ns, 1.0× | 140 ns → 142 ns, 1.0× |
| 50 | 368 ns → 207 ns, 1.8× | 864 ns → 546 ns, 1.6× | 1.1 µs → 780 ns, 1.5× | 2.5 µs → 1.6 µs, 1.5× |
| 100 | 361 ns → 163 ns, 2.2× | 1.3 µs → 847 ns, 1.6× | 1.8 µs → 1.1 µs, 1.7× | 5.1 µs → 2.5 µs, 2.0× |
| 1,000 | 1.1 µs → 292 ns, 3.9× | 13.0 µs → 8.2 µs, 1.6× | 13.7 µs → 9.5 µs, 1.4× | 69.5 µs → 11.7 µs, 5.9× |
| 10,000 | 87.0 µs → 6.1 µs, 14× | 523.9 µs → 351.2 µs, 1.5× | 546.1 µs → 385.9 µs, 1.4× | 598.9 µs → 329.8 µs, 1.8× |
| 100,000 | 2.2 ms → 12.9 µs, 167× | 22.2 ms → 11.8 ms, 1.9× | 20.9 ms → 13.4 ms, 1.6× | 26.8 ms → 11.1 ms, 2.4× |
| 1,000,000 | 85.6 ms → 200.1 µs, 428× | 986.0 ms → 404.0 ms, 2.4× | 731.5 ms → 483.0 ms, 1.5× | 609.8 ms → 344.4 ms, 1.8× |

The digit count of a large coefficient now compares leading bits with a power
of ten instead of building it, which dominated addition. Products and
quotients remain limited by `num-bigint`.

```sh
cargo bench --features alloc --bench fast_elementary
```

## Correctness checks

Pseudorandom operands, including values next to powers of ten, long
mantissas and extreme exponents, ran through both versions in all eight
rounding modes, comparing result words and status flags.

- All seven IEEE formats tested in 30 functions, and 13 fixed and scaled types in
  53, including the directed methods: no differences in 17.4 million comparisons.
- Operands next to 1, 2, powers of ten and multiples of pi/2 in Bid32, Bid64,
  Bid128 and Bid256: no differences in 6.1 million comparisons.
- `Context` at 1 to 200 digits: mpmath agreed with the new result wherever
  the two versions differed. The differences lie next to a representable value or
  a midpoint, mostly in directed rounding. An inexact `log2` next to an integer
  also keeps all its digits now, such as `1.0000` instead of `1`.
- Powers and logarithms with an exact result, 1,632 cases: the previous version
  returned a neighbor in 394 of them, and the new one in none.

`cargo test --release enclose` checks the claimed error bounds of each
kernel against the 128-place functions. The bounds are derived in comments
and have not been formally verified.
