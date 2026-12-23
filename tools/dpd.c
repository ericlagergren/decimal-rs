// Generate raw and canonical DPD words and independent decimal strings.
// decNumber's default build uses little-endian interchange storage.
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#define DECNUMDIGITS 34
#include "decimal32.h"
#include "decimal64.h"
#include "decimal128.h"

#if __BYTE_ORDER__ != __ORDER_LITTLE_ENDIAN__
#error This oracle requires a little-endian host
#endif

typedef unsigned __int128 u128;

static void show(u128 n) {
    printf("%016llx%016llx ", (unsigned long long)(n >> 64), (unsigned long long)n);
}

#define CONVERT(W) case W: {                                      \
    decimal##W x, y;                                              \
    memcpy(&x, &bits, sizeof x);                                  \
    decimal##W##ToString(&x, text);                               \
    decimal##W##Canonical(&y, &x);                                \
    memcpy(&canonical, &y, sizeof y);                             \
    break;                                                        \
}

static void emit(int width, u128 bits) {
    char text[DECIMAL128_String];
    u128 canonical = 0;
    switch (width) {
        CONVERT(32)
        CONVERT(64)
        CONVERT(128)
    }
    printf("%d ", width);
    show(bits);
    show(canonical);
    puts(text);
}

int main(void) {
    for (int width = 32; width <= 128; width *= 2) {
        int count = width == 32 ? 2 : width == 64 ? 5 : 11;
        int shift = 10 * count;
        u128 continuation = (((u128)1 << (width - 6 - shift)) - 1) << shift;
        for (int prefix = 0; prefix < 64; prefix++) {
            // Sweep each declet independently, varying both the sign
            // and combination field and alternating exponent extremes.
            for (int i = 0; i < count; i++) {
                for (int d = 0; d < 1024; d++) {
                    u128 bits = (u128)prefix << (width - 6) | (u128)d << (10 * i);
                    if ((i + d) % 2) bits |= continuation;
                    emit(width, bits);
                }
            }
        }
    }
    return ferror(stdout) != 0;
}
