#include <wasm.h>
#include <assert.h>
#include <pthread.h>

static void *increment(void *ptr) {
    wasm_val_t out;
    wasm_val_vec_t empty = WASM_EMPTY_VEC, result = {1, &out};
    for (int i = 0; i < 2048; ++i)
        assert(!wasm_func_call((wasm_func_t *)ptr, &empty, &result));
    return NULL;
}

int main(void) {
    wasm_engine_t *engine = wasm_engine_new();
    wasm_store_t *store = wasm_store_new(engine);
    wasm_module_t *module = igata_module_new(store);
    wasm_importtype_vec_t types;
    wasm_module_imports(module, &types);
    assert(types.size == 7);
    wasm_global_t *host[7];
    for (size_t i = 0; i < 7; ++i) {
        wasm_val_t v = i == 2 ? igata_v128(0, 0) : WASM_I32_VAL(0);
        if (i == 5) v = igata_ref_value(WASM_FUNCREF, NULL);
        if (i == 6) v = WASM_REF_VAL(NULL);
        host[i] = wasm_global_new(store,
            wasm_externtype_as_globaltype_const(wasm_importtype_type(types.data[i])), &v);
        assert(host[i]);
    }
    wasm_importtype_vec_delete(&types);
    wasm_extern_vec_t first = WASM_ARRAY_VEC(host);
    wasm_instance_t *provider = wasm_instance_new(store, module, &first, NULL);
    assert(provider);
    wasm_extern_vec_t exports;
    wasm_instance_exports(provider, &exports);
    wasm_extern_t **p = exports.data;
    wasm_extern_t *items[] = {p[0], p[1], p[2], p[3], p[4], p[14], p[6]};
    wasm_extern_vec_t imports = WASM_ARRAY_VEC(items);
    assert(wasm_global_same(p[3], p[4]));
    for (size_t i = 0; i < 7; ++i) {
        if (i == 1) continue;
        items[1] = p[i];
        assert(!wasm_instance_new(store, module, &imports, NULL));
    }
    items[1] = p[1];
    wasm_instance_t *consumer = wasm_instance_new(store, module, &imports, NULL);
    assert(consumer);
    wasm_extern_vec_t linked;
    wasm_instance_exports(consumer, &linked);
    wasm_extern_t **c = linked.data;
    assert(wasm_global_same(p[3], c[5]));
    wasm_val_t out, v = igata_v128(19, 23);
    wasm_val_vec_t in = {1, &v}, result = {1, &out}, empty = WASM_EMPTY_VEC;
    assert(!wasm_func_call(p[7], &empty, &result) && out.of.i32 == 42);
    assert(!wasm_func_call(c[15], &empty, &result) && out.of.i32 == 42);
    assert(!wasm_func_call(c[17], &empty, &result));
    assert(wasm_ref_same(out.of.ref, p[7]));
    wasm_val_delete(&out);
    assert(!wasm_func_call(c[16], &empty, &empty));
    assert(!wasm_func_call(c[15], &empty, &result) && out.of.i32 == 0);
    wasm_global_get(p[14], &out);
    assert(wasm_ref_same(out.of.ref, c[7]));
    wasm_val_delete(&out);
    assert(!wasm_func_call(c[18], &empty, &empty));
    wasm_global_get(p[6], &out);
    wasm_val_t object;
    wasm_val_vec_t object_result = {1, &object};
    assert(!wasm_func_call(c[19], &empty, &object_result));
    assert(wasm_ref_same(out.of.ref, object.of.ref));
    wasm_val_delete(&out);
    wasm_val_delete(&object);
    assert(!wasm_func_call(c[8], &in, &result));
    assert(out.of.v128.lo == 13 && out.of.v128.hi == 17);
    wasm_global_get(p[2], &out);
    assert(out.of.v128.lo == 19 && out.of.v128.hi == 23);
    assert(!wasm_func_call(p[9], &empty, &result) && out.of.i32 == 9);
    assert(!wasm_func_call(c[10], &empty, &result) && out.of.i32 == 16);
    assert(!wasm_func_call(p[12], &empty, &empty));
    pthread_t worker;
    assert(!pthread_create(&worker, NULL, increment, p[9]));
    increment(c[10]);
    assert(!pthread_join(worker, NULL));
    assert(!wasm_func_call(c[11], &empty, &result) && out.of.i32 == 16384);
    v = WASM_I32_VAL(31);
    assert(!igata_global_set(p[3], &v));
    assert(!wasm_func_call(c[11], &empty, &result) && out.of.i32 == 31);
    wasm_trap_t *trap = wasm_func_call(c[13], &empty, &empty);
    assert(trap && trap->code == 4);
    wasm_trap_delete(trap);
    assert(!wasm_func_call(p[7], &empty, &result) && out.of.i32 == 27);
    for (size_t i = 0; i < 7; ++i) wasm_global_delete(host[i]);
    wasm_extern_vec_delete(&exports);
    wasm_instance_delete(provider);
    wasm_global_get(c[5], &out);
    assert(out.of.i32 == 31);
    wasm_extern_vec_delete(&linked);
    wasm_instance_delete(consumer);
    wasm_module_delete(module);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
}
