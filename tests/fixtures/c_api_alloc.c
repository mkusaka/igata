#include "c_api_alloc.h"

int main(void) {
    assert(IGATA_PACKET_SLOTS == 4 && sizeof(igata_packet_t) <= 88);
    wasm_instance_t *vm = igata_instance_new(1000000, NULL);
    wasm_func_t *add = igata_find(vm, "add", 3), *mix = igata_find(vm, "mix", 3);
    wasm_val_t in[] = {WASM_I32_VAL(40), WASM_I32_VAL(2)}, result[3];
    wasm_val_t wide[] = {igata_v128(1, 2), WASM_I32_VAL(42), igata_v128(3, 4)};
    wasm_val_vec_t scalar = WASM_ARRAY_VEC(in), one = {1, result};
    wasm_val_vec_t vector = WASM_ARRAY_VEC(wide), three = WASM_ARRAY_VEC(result);
    size_t a = measure(add, scalar, one);
    size_t b = measure(mix, vector, three);
    printf("4096 warm calls. Scalar allocations %zu. Vector allocations %zu.\n", a, b);
    assert(a == 0 && b == 0);
    wasm_func_delete(mix);
    wasm_func_delete(add);
    wasm_instance_delete(vm);
    return 0;
}
