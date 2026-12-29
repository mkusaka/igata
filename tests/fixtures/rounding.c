// Independent hardware oracle. Each process changes only its own FP state.
#include <fenv.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

static uint64_t next(uint64_t *x) {
    *x ^= *x << 13;
    *x ^= *x >> 7;
    *x ^= *x << 17;
    return *x;
}

static uint64_t reference(unsigned op, uint64_t x, uint64_t y) {
    uint32_t lo = x, hi = y;
    float a, b, r = 0;
    double c, d, s = 0;
    memcpy(&a, &lo, 4);
    memcpy(&b, &hi, 4);
    memcpy(&c, &x, 8);
    memcpy(&d, &y, 8);
    switch (op) {
        case 0: r = sqrtf(a); break;
        case 1: r = a + b; break;
        case 2: r = a - b; break;
        case 3: r = a * b; break;
        case 4: r = a / b; break;
        case 5: s = sqrt(c); break;
        case 6: s = c + d; break;
        case 7: s = c - d; break;
        case 8: s = c * d; break;
        case 9: s = c / d; break;
        case 10: r = (float)(int32_t)x; break;
        case 11: r = (float)lo; break;
        case 12: r = (float)(int64_t)x; break;
        case 13: r = (float)x; break;
        case 14: r = (float)c; break;
        case 15: s = (double)(int32_t)x; break;
        case 16: s = (double)lo; break;
        case 17: s = (double)(int64_t)x; break;
        case 18: s = (double)x; break;
        case 19: s = (double)a; break;
    }
    if (op < 5 || (op >= 10 && op < 15)) {
        memcpy(&lo, &r, 4);
        return lo;
    }
    memcpy(&x, &s, 8);
    return x;
}

int main(void) {
    const int modes[] = { FE_UPWARD, FE_DOWNWARD, FE_TOWARDZERO };
    const uint64_t specials[] = {
        0, 1, UINT64_MAX, 0x80000000, 0x8000000000000000ULL,
        0x7f7fffff, 0x7fefffffffffffffULL, 0x7f800000,
        0x7ff0000000000000ULL, 0x800000, 0x10000000000000ULL,
        0x3f800000, 0x3ff0000000000000ULL, 0xbf800000, 0xbff0000000000000ULL,
        0x8000000000000001ULL
    };
    for (int m = 0; m < 3; ++m) {
        if (fesetround(modes[m]) != 0) return 1;
        for (unsigned op = 0; op < 20; ++op) {
            uint64_t state = 123456789;
            for (unsigned i = 0; i < 8192; ++i) {
                uint64_t x = i < 256 ? specials[i / 16] : next(&state);
                uint64_t y = i < 256 ? specials[i % 16] : next(&state);
                uint64_t record[] = {x, y, reference(op, x, y)};
                if (fwrite(record, sizeof(record), 1, stdout) != 1) return 2;
            }
        }
    }
    return 0;
}
