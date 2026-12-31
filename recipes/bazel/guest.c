#include <stdint.h>
uint32_t bazel_mix(uint32_t a, uint32_t b) {
    return (a * UINT32_C(37)) ^ b;
}
