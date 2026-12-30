/* Link this probe with the GNU --wrap options in tests/c_api.rs.
 * Count calls instead of timing a shared CI worker. */
#include "wasm.h"
#include <assert.h>
#include <stdio.h>

static volatile size_t allocations;
void *__real_malloc(size_t);
void *__real_calloc(size_t, size_t);
void *__real_realloc(void *, size_t);
int __real_posix_memalign(void **, size_t, size_t);
void *__wrap_malloc(size_t n) { ++allocations; return __real_malloc(n); }
void *__wrap_calloc(size_t n, size_t size) { ++allocations; return __real_calloc(n, size); }
void *__wrap_realloc(void *p, size_t n) { ++allocations; return __real_realloc(p, n); }
int __wrap_posix_memalign(void **p, size_t align, size_t n) {
    ++allocations;
    return __real_posix_memalign(p, align, n);
}

static size_t measure(wasm_func_t *f, wasm_val_vec_t args, wasm_val_vec_t out) {
    assert(!wasm_func_call(f, &args, &out));
    allocations = 0;
    for (unsigned i = 0; i < 4096; ++i) {
        assert(!wasm_func_call(f, &args, &out));
        assert(out.data[0].of.i32 == 42);
    }
    return allocations;
}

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
