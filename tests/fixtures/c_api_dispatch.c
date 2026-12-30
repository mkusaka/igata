#include <wasm.h>
#include <assert.h>
#include <stdio.h>
#include <time.h>

static wasm_trap_t *add(void *env, const wasm_val_vec_t *args, wasm_val_vec_t *out) {
    int32_t step = *(int32_t *)env;
    out->data[0] = WASM_I32_VAL(args->data[0].of.i32 + step);
    return NULL;
}
static void sample(wasm_func_t *func, int32_t iterations, int32_t step) {
    wasm_val_t in = WASM_I32_VAL(iterations), value;
    wasm_val_vec_t args = {1, &in}, out = {1, &value};
    assert(!wasm_func_call(func, &args, &out));
    assert(value.of.i32 == iterations * step);
}
int main(void) {
    const int32_t count = 1000000;
    int32_t steps[IGATA_IMPORT_COUNT];
    igata_host_func_t imports[IGATA_IMPORT_COUNT];
    for (size_t i = 0; i < IGATA_IMPORT_COUNT; ++i) {
        steps[i] = (int32_t)i + 1;
        imports[i].callback = add;
        imports[i].env = &steps[i];
    }
    igata_limits_t limits = igata_limits_default();
    limits.fuel = UINT64_MAX;
    wasm_instance_t *vm = igata_instance_with_imports(limits, imports, IGATA_IMPORT_COUNT, NULL);
    assert(vm);
    wasm_extern_vec_t ex;
    wasm_instance_exports(vm, &ex);
    assert(ex.size == 2);
    for (size_t i = 0; i < ex.size; ++i) {
        int32_t step = i ? IGATA_IMPORT_COUNT : 1;
        sample(ex.data[i], 50000, step);
        clock_t start = clock();
        sample(ex.data[i], count, step);
        clock_t end = clock();
        assert(start != (clock_t)-1 && end > start);
        printf("%.3f\n", 1e9 * (double)(end - start) / ((double)CLOCKS_PER_SEC * count));
    }
    wasm_extern_vec_delete(&ex);
    wasm_instance_delete(vm);
    return 0;
}
