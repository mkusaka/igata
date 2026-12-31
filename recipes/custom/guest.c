#include <stdint.h>
uint32_t custom_mix(uint32_t a, uint32_t b) {
    return (a ^ b) * UINT32_C(17);
}
