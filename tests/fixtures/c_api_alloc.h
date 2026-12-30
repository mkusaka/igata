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
        assert((out.data[0].kind == WASM_I32 && out.data[0].of.i32 == 42) ||
               (out.data[0].kind == IGATA_V128 && out.data[0].of.v128.lo == 42));
    }
    return allocations;
}
