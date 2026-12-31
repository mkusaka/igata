#include <stdint.h>
uint32_t make_mix(uint32_t a, uint32_t b) {
    return (a * UINT32_C(33)) ^ (b + UINT32_C(7));
}
