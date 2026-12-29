#define _POSIX_C_SOURCE 200809L
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

static uint64_t now(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t) != 0) abort();
    return (uint64_t)t.tv_sec * UINT64_C(1000000000) + (uint64_t)t.tv_nsec;
}

static uint32_t rotate(uint32_t x, uint32_t k) {
    return (x << k) | (x >> (32 - k));
}

int main(int argc, char **argv) {
    if (argc != 3) return 1;
    uint32_t n = (uint32_t)strtoul(argv[1], NULL, 10);
    uint32_t total = (uint32_t)strtoul(argv[2], NULL, 10);
    const char *names[] = {"mix", "ring", "calls"};
    uint32_t ring[4096] = {0};
    for (unsigned kernel = 0; kernel < 3; kernel++) {
        for (uint32_t sample = 0; sample < total; sample++) {
            uint32_t s = sample * UINT32_C(2654435761);
            uint64_t begin = now();
            switch (kernel) {
                case 0:
                    for (uint32_t i = n; i; i--)
                        s = (rotate(s, 7) ^ i) * UINT32_C(16777619);
                    break;
                case 1:
                    for (uint32_t i = n; i; i--) {
                        ring[i & 4095] = s;
                        s = rotate(ring[s & 4095] + i, 5);
                    }
                    break;
                case 2:
                    for (uint32_t i = n; i; i--) s = rotate(s ^ i, 13);
                    break;
            }
            uint64_t elapsed = now() - begin;
            printf("%s %" PRIu32 " %" PRIu64 "\n", names[kernel], s, elapsed);
        }
    }
    return 0;
}
