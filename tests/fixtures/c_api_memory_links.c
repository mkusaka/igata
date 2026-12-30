#include <wasm.h>
#include <assert.h>

int main(void) {
    wasm_config_t *config = wasm_config_new();
    config->max_pages = 8;
    wasm_engine_t *engine = wasm_engine_new_with_config(config);
    wasm_store_t *store = wasm_store_new(engine);
    wasm_module_t *module = igata_module_new(store);
    wasm_importtype_vec_t types;
    wasm_module_imports(module, &types);
    assert(types.size == 3);
    wasm_memory_t *a = wasm_memory_new(store,
        wasm_externtype_as_memorytype_const(wasm_importtype_type(types.data[0])));
    wasm_memory_t *s = wasm_memory_new(store,
        wasm_externtype_as_memorytype_const(wasm_importtype_type(types.data[2])));
    wasm_importtype_vec_delete(&types);
    wasm_extern_t *items[] = {a, a, s};
    wasm_extern_vec_t imports = WASM_ARRAY_VEC(items);
    wasm_trap_t *trap = NULL;
    wasm_instance_t *provider = wasm_instance_new(store, module, &imports, &trap);
    assert(provider && !trap);
    wasm_extern_vec_t exports;
    wasm_instance_exports(provider, &exports);
    wasm_extern_t **p = exports.data;
    assert(wasm_memory_same(p[0], p[1]));
    assert(wasm_memory_data(p[0]) && !wasm_memory_data(p[2]));
    assert(wasm_memory_grow(p[3], 1));
    items[0] = p[3];
    items[1] = p[1];
    items[2] = p[2];
    /* The current size is sufficient, but the declared maximum is too high. */
    assert(!wasm_instance_new(store, module, &imports, &trap) && trap);
    wasm_trap_delete(trap);
    items[0] = p[2];
    assert(!wasm_instance_new(store, module, &imports, &trap) && trap);
    wasm_trap_delete(trap);
    items[0] = p[0];
    wasm_instance_t *consumer = wasm_instance_new(store, module, &imports, &trap);
    assert(consumer && !trap);
    wasm_extern_vec_t linked;
    wasm_instance_exports(consumer, &linked);
    wasm_extern_t **c = linked.data;
    assert(wasm_memory_same(c[4], p[0]) && wasm_memory_same(c[5], p[2]));
    assert(!memcmp(wasm_memory_data(p[0]), "abcdef", 6));
    wasm_val_t value;
    wasm_val_vec_t out = {1, &value}, empty = WASM_EMPTY_VEC;
    assert(!wasm_func_call(c[6], &empty, &empty));
    assert(!memcmp(wasm_memory_data(p[1]), "aabcde", 6));
    assert(!wasm_func_call(p[11], &empty, &empty));
    assert(igata_memory_read_at(c[4], 12, 4).value == 202);
    assert(!wasm_func_call(c[7], &empty, &out) && value.of.i64 == 0);
    assert(!wasm_func_call(p[8], &empty, &out) && value.of.i64 == 1);
    trap = wasm_func_call(p[10], &empty, &out);
    assert(trap && trap->code == 18);
    wasm_trap_delete(trap);
    assert(!wasm_func_call(c[9], &empty, &out) && value.of.i32 == 1);
    assert(wasm_memory_size(p[0]) == 2 && wasm_memory_size(c[4]) == 2);
    /* Seven pages live in each instance. Growing either private alias
       would cost the consumer two pages. */
    assert(!wasm_memory_grow(p[0], 1));
    assert(wasm_memory_grow(c[0], 1));
    assert(!wasm_memory_grow(p[2], 1));
    wasm_memory_t *keep = wasm_memory_copy(c[5]);
    wasm_memory_delete(a);
    wasm_memory_delete(s);
    wasm_extern_vec_delete(&exports);
    wasm_instance_delete(provider);
    assert(!wasm_func_call(c[7], &empty, &out) && value.of.i64 == 1);
    wasm_extern_vec_delete(&linked);
    wasm_instance_delete(consumer);
    assert(wasm_memory_grow(keep, 1));
    assert(igata_memory_read_at(keep, 8, 8).value == 2);
    wasm_memory_delete(keep);
    wasm_module_delete(module);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
}
