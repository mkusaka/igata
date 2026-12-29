// Identical calls and seed order to the Rust guest in perf.sh.
#include "perf.h"
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

static uint64_t now(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts)) abort();
    return (uint64_t)ts.tv_sec * UINT64_C(1000000000) + (uint64_t)ts.tv_nsec;
}

int main(int argc, char **argv) {
    if (argc != 4) return 1;
    uint32_t n = (uint32_t)strtoul(argv[1], NULL, 10);
    uint32_t total = (uint32_t)strtoul(argv[2], NULL, 10);
    const char *names[] = {"mix", "ring", "calls"};
    w2c_perf vm;
    wasm_rt_init();
    uint64_t start = now();
    wasm2c_perf_instantiate(&vm);
    printf("init %" PRIu64 "\n", now() - start);
    for (unsigned k = 0; k < 3; k++) {
        for (uint32_t sample = 0; sample < total; sample++) {
            uint32_t seed = sample * UINT32_C(2654435761);
            uint64_t begin = now();
            uint32_t result;
            switch (k) {
                case 0: result = w2c_perf_mix(&vm, seed, n); break;
                case 1: result = w2c_perf_ring(&vm, seed, n); break;
                default: result = w2c_perf_calls(&vm, seed, n); break;
            }
            uint64_t elapsed = now() - begin;
            printf("%s %" PRIu32 " %" PRIu64 "\n", names[k], result, elapsed);
        }
    }
    FILE *ring = fopen(argv[3], "wb");
    if (!ring || fwrite(w2c_perf_memory(&vm)->data, 1, 16384, ring) != 16384 || fclose(ring))
        return 2;
    wasm2c_perf_free(&vm);
    wasm_rt_free();
    return 0;
}
