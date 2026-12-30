#include <wasm.h>
#include <assert.h>

static wasm_trap_t *hook(void *env, const wasm_val_vec_t *args, wasm_val_vec_t *out) {
    wasm_table_t *table = (wasm_table_t *)env;
    assert(!args->size && !out->size);
    wasm_ref_t *second = wasm_table_get(table, 1);
    assert(second && wasm_table_set(table, 0, second));
    wasm_ref_delete(second);
    return NULL;
}

int main(void) {
    wasm_config_t *config = wasm_config_new();
    config->max_table = 9;
    wasm_engine_t *engine = wasm_engine_new_with_config(config);
    wasm_store_t *store = wasm_store_new(engine);
    wasm_module_t *module = igata_module_new(store);
    wasm_importtype_vec_t types;
    wasm_module_imports(module, &types);
    assert(types.size == 4);
    const wasm_tabletype_t *ft = wasm_externtype_as_tabletype_const(wasm_importtype_type(types.data[0]));
    const wasm_tabletype_t *et = wasm_externtype_as_tabletype_const(wasm_importtype_type(types.data[3]));
    wasm_table_t *t = wasm_table_new(store, ft, NULL);
    wasm_table_t *objects = wasm_table_new(store, et, NULL);
    assert(t && objects && wasm_table_size(t) == 2);
    const wasm_functype_t *sig = wasm_externtype_as_functype_const(wasm_importtype_type(types.data[1]));
    wasm_func_t *f = wasm_func_new_with_env(store, sig, hook, t, NULL);
    wasm_store_t *wrong = wasm_store_new(engine);
    wasm_table_t *wrong_table = wasm_table_new(wrong, ft, NULL);
    wasm_extern_t *items[] = {t, f, t, t};
    wasm_extern_vec_t imports = WASM_ARRAY_VEC(items);
    wasm_trap_t *trap = NULL;
    assert(!wasm_instance_new(store, module, &imports, &trap) && trap);
    wasm_trap_delete(trap);
    items[3] = objects;
    items[2] = wrong_table;
    assert(!wasm_instance_new(store, module, &imports, &trap) && trap);
    wasm_trap_delete(trap);
    items[2] = t;
    wasm_instance_t *vm = wasm_instance_new(store, module, &imports, &trap);
    assert(vm && !trap);
    wasm_extern_vec_t exports;
    wasm_instance_exports(vm, &exports);
    wasm_extern_t **e = exports.data;
    assert(wasm_table_same(t, e[0]) && wasm_table_same(e[0], e[1]));
    wasm_ref_t *first = wasm_table_get(t, 0);
    assert(wasm_ref_same(first, wasm_func_as_ref(e[2])));
    assert(!wasm_table_set(objects, 0, first));
    assert(!wasm_table_set(wrong_table, 0, first));
    assert(!wasm_table_grow(wrong_table, 1, first));
    assert(!wasm_table_new(wrong, ft, first));
    wasm_table_t *initialized = wasm_table_new(store, ft, first);
    wasm_ref_t *same = wasm_table_get(initialized, 1);
    assert(wasm_ref_same(first, same));
    wasm_ref_delete(same);
    wasm_table_delete(initialized);
    wasm_importtype_vec_delete(&types);
    wasm_instance_t *peer = wasm_instance_new(store, module, &imports, &trap);
    assert(peer && !trap);
    wasm_extern_vec_t linked;
    wasm_instance_exports(peer, &linked);
    wasm_ref_t *changed = wasm_table_get(t, 0);
    assert(wasm_ref_same(changed, linked.data[2]) && !wasm_ref_same(changed, first));
    wasm_ref_delete(changed);
    wasm_ref_delete(first);
    wasm_val_t v = WASM_I32_VAL(0), r;
    wasm_val_vec_t one = {1, &v}, result = {1, &r}, empty = WASM_EMPTY_VEC;
    wasm_ref_t *active = wasm_table_get(t, 1);
    assert(wasm_ref_same(active, f));
    wasm_ref_delete(active);
    assert(!wasm_func_call(linked.data[9], &empty, &empty));
    assert(!wasm_func_call(e[4], &one, &result) && r.of.i32 == 41);
    assert(!wasm_func_call(e[5], &empty, &result) && r.of.i32 == 2);
    assert(!wasm_table_grow(t, 1, NULL) && wasm_table_size(t) == 3);
    assert(!wasm_func_call(e[6], &empty, &result) && r.of.i32 == 3);
    assert(!wasm_func_call(e[4], &one, &result) && r.of.i32 == 42);
    assert(!wasm_func_call(e[8], &empty, &empty));
    assert(!wasm_func_call(e[4], &one, &result) && r.of.i32 == 41);
    assert(!wasm_func_call(linked.data[4], &one, &result) && r.of.i32 == 41);
    assert(!wasm_func_call(e[7], &empty, &empty) && !wasm_table_get(t, 0));
    wasm_extern_vec_delete(&linked);
    wasm_instance_delete(peer);
    wasm_extern_vec_delete(&exports);
    wasm_instance_delete(vm);
    /* Retained callback tokens keep both instances and their limits live. */
    assert(!wasm_table_grow(t, 1, NULL));
    wasm_table_delete(t);
    wasm_table_delete(objects);
    wasm_func_delete(f);
    wasm_module_delete(module);
    wasm_table_delete(wrong_table);
    wasm_store_delete(wrong);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
}
