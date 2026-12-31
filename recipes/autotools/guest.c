#include <stdint.h>
uint32_t autotools_mix(uint32_t a, uint32_t b) {
    return (a * UINT32_C(31)) ^ b;
}
