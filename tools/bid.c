// GCC decimal floating point oracle. Requires the BID ABI.
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#ifndef __DECIMAL_BID_FORMAT__
#error This target does not use BID
#endif
typedef unsigned __int128 u128;
static uint64_t state = 1739;
static uint64_t word(void) {
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    return state;
}
static void show(u128 n) {
    printf("%016llx%016llx ", (unsigned long long)(n >> 64), (unsigned long long)n);
}
static u128 finite_bits(int width) {
    // Include both steering patterns, noncanonical coefficients and both signs.
    u128 v;
    do {
        v = ((u128)word() << 64 | word()) >> (128 - width);
    } while (((v >> (width - 6)) & 31) >= 30);
    return v;
}
#define RUN(T, B, W) do {                                          \
    B a = finite_bits(W), b = finite_bits(W), z;                              \
    T x, y;                                                        \
    memcpy(&x, &a, sizeof x); memcpy(&y, &b, sizeof y);             \
    T result[4] = {x + y, x - y, x * y, x / y};                    \
    printf("%d ", W); show(a); show(b);                            \
    for (int j = 0; j < 4; j++) {                                 \
        memcpy(&z, &result[j], sizeof z); show(z);                 \
    }                                                              \
    puts("");                                                      \
} while (0)
int main(void) {
    for (int i = 0; i < 3000; i++) {
        RUN(_Decimal32, uint32_t, 32);
        RUN(_Decimal64, uint64_t, 64);
        RUN(_Decimal128, u128, 128);
    }
}
