#include "igata.h"
#include <assert.h>

static wasm_store_t *store;

static void assert_refused(const wasm_trap_t *trap) {
    wasm_trap_t *copy = wasm_trap_copy(trap);
    wasm_message_t text;
    wasm_trap_message(copy, &text);
    wasm_trap_delete(copy);
    assert(text.size == 8 && !memcmp(text.data, "refused", 8));
    wasm_name_delete(&text);
}

typedef struct { int bias, count, mode; wasm_instance_t *vm; } state;
static wasm_trap_t *add(void *ctx, const wasm_val_vec_t *args, wasm_val_vec_t *results) {
    state *s = (state *)ctx;
    ++s->count;
    assert(args->size == 1 && results->size == 1 && args->data[0].kind == WASM_I32);
    if (s->vm) assert(igata_fuel(s->vm).error == 1);
    if (s->mode == 5 || s->mode == 6) {
        assert(s->vm && !igata_cancel(s->vm).error);
    }
    if (s->mode == 1 || s->mode == 6) {
        wasm_message_t text;
        wasm_name_new_from_string_nt(&text, "refused");
        wasm_trap_t *trap = wasm_trap_new(store, &text);
        wasm_name_delete(&text);
        return trap;
    }
    if (s->mode == 2) results->data[0] = igata_f32(1);
    else if (s->mode == 3) results->size = 0;
    else if (s->mode != 4) results->data[0] = igata_i32(args->data[0].of.i32 + s->bias);
    return NULL;
}
static wasm_trap_t *mix(void *ctx, const wasm_val_vec_t *args, wasm_val_vec_t *results) {
    assert(!ctx && args->size == 2 && results->size == 2);
    assert(args->data[1].kind == IGATA_V128 && args->data[1].of.v128.hi == UINT64_MAX);
    results->data[0] = igata_v128(args->data[1].of.v128.hi, args->data[1].of.v128.lo);
    results->data[1] = igata_i64(args->data[0].of.i32);
    return NULL;
}
int main(void) {
    wasm_engine_t *engine = wasm_engine_new();
    store = wasm_store_new(engine);
    assert(igata_import_count() == 3);
    assert(igata_imports[2].signature.len == 4);
    assert(!memcmp(igata_imports[2].signature.name, "mix", 4));
    assert(igata_imports[0].module_len == 4 && !memcmp(igata_imports[0].module, "math", 4));
    state a = {5, 0, 0, NULL}, b = {7, 0, 0, NULL};
    igata_host_func_t f[] = {{add, &a}, {add, &b}, {NULL, NULL}};
    igata_limits_t limits = igata_limits_default();
    wasm_trap_t *trap = NULL;
    assert(!igata_instance_new(100, &trap) && trap->code == 21);
    wasm_trap_delete(trap);
    assert(!igata_instance_with_imports(limits, f, 3, &trap) && trap->code == 21);
    wasm_trap_delete(trap);
    assert(!a.count);
    f[2].callback = mix;
    a.mode = 1;
    assert(!igata_instance_with_imports(limits, f, 3, &trap) && trap->code == 4);
    assert_refused(trap);
    wasm_trap_delete(trap);
    a.mode = 0;
    wasm_instance_t *vm = igata_instance_with_imports(limits, f, 3, &trap);
    assert(vm && !trap && a.count == 2 && !b.count);
    b.vm = vm;
    memset(f, 0, sizeof f);
    wasm_func_t *run = igata_find(vm, "run", 3);
    wasm_val_t out[2];
    wasm_val_vec_t empty = {0, NULL}, results = {1, out};
    assert(!wasm_func_call(run, &empty, &results) && out[0].of.i32 == 42);
    for (int i = 1; i <= 4; ++i) {
        b.mode = i;
        trap = wasm_func_call(run, &empty, &results);
        assert(trap && trap->code == (i == 1 ? 4u : 1u));
        if (i == 1) assert_refused(trap);
        assert(out[0].of.i32 == 42);
        wasm_trap_delete(trap);
    }
    b.mode = 0;
    assert(!wasm_func_call(run, &empty, &results) && b.count == 6);
    wasm_func_t *interrupt = igata_find(vm, "interrupt", 9);
    assert(interrupt);
    for (int mode = 5; mode <= 6; ++mode) {
        b.mode = mode;
        out[0] = igata_i64(-123);
        out[1] = igata_i32(77);
        trap = wasm_func_call(interrupt, &empty, &results);
        assert(trap && trap->code == (mode == 5 ? 14u : 4u));
        if (mode == 6) assert_refused(trap);
        wasm_trap_delete(trap);
        assert(results.size == 1 && out[0].kind == WASM_I64 && out[0].of.i64 == -123);
        assert(out[1].kind == WASM_I32 && out[1].of.i32 == 77);
        igata_status_t byte = igata_memory_read(vm, 0, 1);
        assert(!byte.error && byte.value == (uint64_t)(mode - 4));
        assert(!igata_reset_cancel(vm).error);
    }
    b.mode = 0;
    assert(!wasm_func_call(interrupt, &empty, &results));
    assert(out[0].kind == WASM_I32 && out[0].of.i32 == 42 && b.count == 9);
    igata_status_t byte = igata_memory_read(vm, 0, 1);
    assert(!byte.error && byte.value == 3);
    wasm_func_t *vec = igata_find(vm, "vector", 6);
    wasm_val_t args[] = {igata_i32(-1), igata_v128(23, UINT64_MAX)};
    wasm_val_vec_t pair = {2, args};
    results.size = 2;
    assert(!wasm_func_call(vec, &pair, &results));
    assert(out[0].of.v128.lo == UINT64_MAX && out[0].of.v128.hi == 23);
    assert(out[1].of.i64 == -1);
    wasm_func_delete(run);
    wasm_func_delete(interrupt);
    wasm_func_delete(vec);
    wasm_instance_delete(vm);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
    return 0;
}
