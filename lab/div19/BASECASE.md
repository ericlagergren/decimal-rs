# Exact division in radix 10¹⁹

This crate divides unsigned integers already stored in little-endian decimal limbs.
Each limb holds 19 decimal digits. It is a standalone base case for decimal
coefficient arithmetic. The default library is stable Rust, `no_std`, allocation-free,
dependency-free, safe and usable during constant evaluation. The optional comparison
harness uses C FFI. No repository changes are required.

```rust
use div19::{BASE, div_rem};
let mut a = [1, 0, 1]; // B² + 1
let d = [1, 1];        // B + 1
let mut q = [0; 2];
let (nq, nr) = div_rem(&mut a, &d, &mut q).unwrap();
assert_eq!(&q[..nq], &[BASE - 1]);
assert_eq!(&a[..nr], &[2]);
```

The input dividend doubles as remainder storage. For significant input lengths
n and m, provide max(n − m + 1, 0) quotient slots. High zeroes are allowed.
The returned lengths count significant limbs, with length zero for zero. Both
buffers are zero-filled above their results. The dedicated `div_word` keeps the
dividend intact, writes as many quotient digits as the input slice length
and returns a scalar remainder. Errors leave outputs unchanged.

For a decimal floating-point operation the caller still chooses the scale,
applies signs and handles rounding, exponent limits and status flags. With an
exact remainder, a nearest-rounding decision can compare R with V − R, avoiding
an extra limb for 2R. An exact tie occurs when R = V − R.

## Design

Let B = 10¹⁹ and W = 2⁶⁴. Two digits fit in a u128, and even B² is below
2¹²⁷. Three digits can require 190 bits. The key is to divide a shifted
prefix, then recover the **signed residual** using only the low 128 bits.
The code uses no floating point or heap scratch and never rescales the full input.
There is one reciprocal setup per multi-limb division. The main loop uses
multiplication, shifts, additions, comparisons and bounded corrections.

For a divisor V of m ≥ 2 digits, put L = B^(m−2) and V = D L + E, where
B ≤ D < B² and 0 ≤ E < L. The two leading digits D stay packed in a u128.
At each position, the dividend window U satisfies 0 ≤ U < BV. Write
U = P L + F with 0 ≤ F < L. Its leading three-digit value is P = X B + y.
Initially X is just the most significant dividend digit. Later X is the
packed leading pair of the preceding remainder. In either case X ≤ D.

1. Set k = bit_length(D) − 64 and d = floor(D/2^k). Thus 0 ≤ k ≤ 63
   and W/2 ≤ d < W. Precompute the reciprocal of d once.
2. Form T = floor(P/2^k) from the high and low parts of X times B plus y.
   Set t = min(B−1, floor(T/d)) using Möller–Granlund Algorithm 4.
3. Recover P − tD by wrapping arithmetic modulo 2¹²⁸ and read its sign.
   While negative, decrement t and add D. This takes at most two corrections.
4. Subtract tE from F in place. Its outgoing borrow c reduces the packed
   residual by c. If that makes it negative, decrement t once and add V back.
5. Emit t. The remaining value is below V. Carry its leading pair directly
   into the next step, bringing down one new digit. Split the pair only once
   when returning the final remainder.

When m = 2 the tail is empty. The whole division then runs on the packed
remainder. With m > 2 the tail multiply-subtract dominates for long quotients.
For n ≥ m, arithmetic work is O((n − m + 1)m), plus linear validation and
output clearing. Auxiliary storage is O(1) beyond the input and output buffers.
Balanced inputs remain quadratic. The routines are variable-time.

## Why the estimate and corrections work

Put S = 2^k, so D = dS + e with 0 ≤ e < S. Because P < (D+1)B,
T < (d+1)B < dW. Thus the normalized binary division has a one-word
quotient, including when X = D. The 128-bit construction of T discards
only zeros above bit 127.

Truncating the divisor gives an upper bound since
floor(T/d) = floor(P/(dS)) ≥ floor(P/D). Capping at B−1 is safe because
U < BV. Before correction the residual obeys

    P − tD ≥ −t e > −B·2⁶³ > −2¹²⁷.

It is below D unless the cap applies. Even at the cap it is at most
D + B − 1 ≤ B² + B − 2 < 2¹²⁷. This proves that the signed interpretation
of the low 128 bits is exact. Also t e < B S < 2D, proving the
two-decrement bound. After this loop t = min(B−1, floor(P/D)).
The inequality t ≥ floor(U/V) follows from V ≥ D L and F < L.

For the low digits, c = ceil((tE − F)/L) satisfies 0 ≤ c ≤ t < B ≤ D.
The low subtraction leaves G = F − tE + cL in [0,L). Hence the true
residual is (P − tD − c)L + G. If negative, adding V once suffices
since D ≥ B > c. The corrected residual is strictly below V because it
was negative before adding V. If already nonnegative it is below V by
the upper-bound property of t. This proves the loop invariant for the
next digit and the final Euclidean identity.

### Tail kernel

For current digits v and u, form p = t v + (B−1−u) < B². Split p into
hB + l **before** applying the previous borrow b. The output digit is
(B−1−l−b) mod B and the next borrow is h + [b > B−1−l].
Equivalently it is floor((p+b)/B), which is at most t if b ≤ t.
Only the final subtraction depends on the previous iteration's borrow.

The fixed-radix split can drop the final correction from the general
binary reciprocal routine. Put p = H W + J and W² = M B + K.
Here K = 3374607431768211456. Set z = H M + J. Then

    0 ≤ p/B − z/W = H K/(B W) + J(W−B)/(B W)
                    < B K/W² + (W−B)/B < 0.944.

So floor(z/W)+1 is exact or one high. The following sign test applies to
both this split and the single-digit divisor routine.

### Single-digit divisors

The identity divisor is a copy. Up to three input digits use direct division.
For longer arrays and 2 ≤ d < B, precompute M = floor(W B/d) and
J = floor(2W/d). For remainder r < d and next digit a < B compute

    z = r M + floor(a J/2)
    t = floor(z/W) + 1
    w = (r B + a − t d) mod W

Writing N = r B + a, the reciprocal truncation error satisfies

    0 ≤ W N/d − z < r + a/2 + 1 ≤ 1.5 B + 1 < W.

Both r M and z are below WB. The product a J also fits because d ≥ 2.
Thus t is either exact or one high. To detect which, let f = (z mod W)/W.
The signed residual belongs to [d(f−1), df). A nonnegative residual is
at most z mod W. A negative one wraps to at least W + d(f−1) > W f
because d < W and f < 1. Therefore w > (z mod W) means decrement t and
add d to w modulo W. The same proof works for the fixed split with d = B.

See proofs/verify.py for the machine-checked subset of the arithmetic contracts.

