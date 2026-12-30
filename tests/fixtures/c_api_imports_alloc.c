#include "c_api_alloc.h"

static wasm_trap_t *add(void *env, const wasm_val_vec_t *args, wasm_val_vec_t *out) {
    out->data[0] = WASM_I32_VAL(*(int *)env + args->data[0].of.i32);
    return NULL;
}
static wasm_trap_t *mix(void *env, const wasm_val_vec_t *args, wasm_val_vec_t *out) {
    assert(!env);
    out->data[0] = igata_v128(args->data[1].of.v128.hi, args->data[1].of.v128.lo);
    out->data[1] = WASM_I64_VAL(args->data[0].of.i32);
    return NULL;
}
int main(void) {
    int a = 5, b = 7;
    igata_host_func_t imports[] = {{add, &a}, {add, &b}, {mix, NULL}};
    wasm_instance_t *vm = igata_instance_with_imports(igata_limits_default(), imports, 3, NULL);
    assert(vm && IGATA_PACKET_SLOTS == 2);
    wasm_func_t *run = igata_find(vm, "run", 3), *wide = igata_find(vm, "vector", 6);
    wasm_val_t args[] = {WASM_I32_VAL(5), igata_v128(6, 42)}, results[2];
    wasm_val_vec_t input = WASM_ARRAY_VEC(args), out = WASM_ARRAY_VEC(results);
    wasm_val_vec_t empty = WASM_EMPTY_VEC, one = {1, results};
    size_t simple = measure(run, empty, one);
    size_t vector = measure(wide, input, out);
    printf("4096 warm callback calls. Scalar allocations %zu. Vector allocations %zu.\n", simple, vector);
    assert(simple == 0 && vector == 0);
    wasm_func_delete(run);
    wasm_func_delete(wide);
    wasm_instance_delete(vm);
    return 0;
}
