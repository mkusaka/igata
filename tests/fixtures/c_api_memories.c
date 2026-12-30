#include <wasm.h>
#include <assert.h>

static wasm_trap_t *touch(void *env, const wasm_val_vec_t *in, wasm_val_vec_t *out) {
    assert(!in->size && !out->size);
    wasm_memory_t *m = (wasm_memory_t *)env;
    assert(igata_memory_read_at(m, 0, 4).value == 41);
    assert(!igata_memory_write_at(m, 0, 4, 42).error);
    return NULL;
}
int main(void) {
    wasm_config_t *config = wasm_config_new();
    config->max_pages = 7;
    wasm_engine_t *engine = wasm_engine_new_with_config(config);
    wasm_store_t *store = wasm_store_new(engine);
    wasm_module_t *module = igata_module_new(store);
    wasm_importtype_vec_t types;
    wasm_module_imports(module, &types);
    assert(types.size == 4);
    const wasm_memorytype_t *mem = wasm_externtype_as_memorytype_const(wasm_importtype_type(types.data[0]));
    const wasm_memorytype_t *shared = wasm_externtype_as_memorytype_const(wasm_importtype_type(types.data[3]));
    assert(wasm_memorytype_limits(mem)->max == 3);
    wasm_memory_t *a = wasm_memory_new(store, mem);
    wasm_memory_t *s = wasm_memory_new(store, shared);
    assert(a && s && wasm_memory_data(a) && !wasm_memory_data(s));
    wasm_memory_data(a)[8] = 77;
    const wasm_functype_t *ft = wasm_externtype_as_functype_const(wasm_importtype_type(types.data[1]));
    wasm_func_t *f = wasm_func_new_with_env(store, ft, touch, a, NULL);
    wasm_importtype_vec_delete(&types);
    wasm_extern_t *items[] = {a, f, a, a};
    wasm_extern_vec_t imports = WASM_ARRAY_VEC(items);
    wasm_trap_t *trap = NULL;
    assert(!wasm_instance_new(store, module, &imports, &trap) && trap);
    wasm_trap_delete(trap);
    items[3] = s;
    wasm_instance_t *vm = wasm_instance_new(store, module, &imports, &trap);
    assert(vm && !trap && wasm_memory_data(a)[8] == 77);
    wasm_extern_vec_t exports;
    wasm_instance_exports(vm, &exports);
    wasm_extern_t **e = exports.data;
    assert(wasm_memory_same(e[0], a) && wasm_memory_same(e[1], a) && wasm_memory_same(e[2], s));
    wasm_val_t value;
    wasm_val_vec_t out = {1, &value}, empty = WASM_EMPTY_VEC;
    assert(!wasm_func_call(e[3], &empty, &out) && value.of.i32 == 42);
    assert(!wasm_func_call(e[4], &empty, &out) && value.of.i32 == 1);
    assert(wasm_memory_size(a) == 2 && wasm_memory_grow(a, 1));
    assert(!wasm_func_call(e[4], &empty, &out) && value.of.i32 == -1);
    assert(wasm_memory_data_size(e[1]) == 3 * 65536);
    assert(!wasm_memory_grow(s, 1));
    assert(!wasm_func_call(e[5], &empty, &empty));
    assert(igata_memory_read_at(s, 0, 4).value == 42);
    trap = wasm_func_call(e[6], &empty, &out);
    assert(trap && trap->code == 18);
    wasm_trap_delete(trap);
    wasm_func_delete(f);
    wasm_memory_delete(a);
    wasm_memory_delete(s);
    wasm_memory_t *kept = wasm_memory_copy(e[2]);
    wasm_instance_delete(vm);
    assert(!wasm_memory_grow(kept, 1));
    assert(wasm_memory_data(e[0])[1] == 42);
    wasm_extern_vec_delete(&exports);
    assert(wasm_memory_grow(kept, 1));
    wasm_memory_delete(kept);
    wasm_module_delete(module);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
}
