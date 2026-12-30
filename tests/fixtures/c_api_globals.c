#include <wasm.h>
#include <assert.h>

static wasm_trap_t *touch(void *ctx, const wasm_val_vec_t *args, wasm_val_vec_t *out) {
    assert(!args->size && !out->size);
    wasm_global_t *g = (wasm_global_t *)ctx;
    wasm_val_t value;
    wasm_global_get(g, &value);
    assert(value.of.i32 == 41);
    ++value.of.i32;
    wasm_global_set(g, &value);
    return NULL;
}

int main(void) {
    wasm_engine_t *engine = wasm_engine_new();
    wasm_store_t *store = wasm_store_new(engine);
    wasm_module_t *module = igata_module_new(store);
    wasm_importtype_vec_t info;
    wasm_module_imports(module, &info);
    assert(info.size == 5);
    const wasm_globaltype_t *constant = wasm_externtype_as_globaltype_const(wasm_importtype_type(info.data[0]));
    const wasm_globaltype_t *mutable = wasm_externtype_as_globaltype_const(wasm_importtype_type(info.data[1]));
    const wasm_globaltype_t *vector = wasm_externtype_as_globaltype_const(wasm_importtype_type(info.data[4]));
    assert(wasm_globaltype_mutability(constant) == WASM_CONST);
    assert(wasm_globaltype_mutability(mutable) == WASM_VAR);
    wasm_val_t v = WASM_I32_VAL(40);
    wasm_global_t *seed = wasm_global_new(store, constant, &v);
    v = WASM_I32_VAL(0);
    wasm_global_t *cell = wasm_global_new(store, mutable, &v);
    assert(!wasm_global_new(store, vector, &v));
    v = igata_v128(7, 11);
    wasm_global_t *wide = wasm_global_new(store, vector, &v);
    const wasm_functype_t *sig = wasm_externtype_as_functype_const(wasm_importtype_type(info.data[2]));
    wasm_func_t *host = wasm_func_new_with_env(store, sig, touch, cell, NULL);
    wasm_importtype_vec_delete(&info);
    wasm_extern_t *items[] = {seed, seed, host, cell, wide};
    wasm_extern_vec_t imports = WASM_ARRAY_VEC(items);
    wasm_trap_t *trap = NULL;
    assert(!wasm_instance_new(store, module, &imports, &trap) && trap);
    wasm_trap_delete(trap);
    items[1] = cell;
    wasm_instance_t *a = wasm_instance_new(store, module, &imports, &trap);
    wasm_instance_t *b = wasm_instance_new(store, module, &imports, &trap);
    assert(a && b && !trap);
    wasm_global_get(cell, &v);
    assert(v.of.i32 == 40 && igata_global_set(seed, &v));
    wasm_extern_vec_t left, right;
    wasm_instance_exports(a, &left);
    wasm_instance_exports(b, &right);
    assert(wasm_global_same(left.data[0], cell) && wasm_global_same(right.data[1], cell));
    wasm_func_delete(host);
    wasm_global_delete(seed);
    wasm_val_vec_t empty = WASM_EMPTY_VEC;
    wasm_val_vec_t result = {1, &v};
    assert(!wasm_func_call(left.data[2], &empty, &result) && v.of.i32 == 42);
    assert(!wasm_func_call(right.data[3], &empty, &result) && v.of.i32 == 42);
    v = igata_v128(13, 17);
    assert(!wasm_func_call(right.data[4], &result, &result));
    assert(v.of.v128.lo == 7 && v.of.v128.hi == 11);
    wasm_global_get(wide, &v);
    assert(v.of.v128.lo == 13 && v.of.v128.hi == 17);
    trap = wasm_func_call(left.data[5], &empty, &empty);
    assert(trap);
    wasm_trap_delete(trap);
    wasm_global_get(cell, &v);
    assert(v.of.i32 == 99);
    wasm_global_delete(wide);
    wasm_global_delete(cell);
    wasm_instance_delete(a);
    wasm_instance_delete(b);
    wasm_global_get(left.data[1], &v);
    assert(v.of.i32 == 99);
    wasm_extern_vec_delete(&left);
    wasm_extern_vec_delete(&right);
    wasm_module_delete(module);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
}
