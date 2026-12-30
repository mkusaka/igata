#include <wasm.h>
#include <assert.h>

static int32_t read_slot(wasm_func_t *fn, int index) {
    wasm_val_t arg = WASM_I32_VAL(index), value;
    wasm_val_vec_t in = {1, &arg}, out = {1, &value};
    assert(!wasm_func_call(fn, &in, &out));
    return value.of.i32;
}

int main(void) {
    wasm_config_t *config = wasm_config_new();
    config->max_table = 15;
    wasm_engine_t *engine = wasm_engine_new_with_config(config);
    wasm_store_t *store = wasm_store_new(engine);
    wasm_module_t *module = igata_module_new(store);
    wasm_importtype_vec_t types;
    wasm_module_imports(module, &types);
    assert(types.size == 3);
    wasm_table_t *a = wasm_table_new(store,
        wasm_externtype_as_tabletype_const(wasm_importtype_type(types.data[0])), NULL);
    wasm_table_t *objects = wasm_table_new(store,
        wasm_externtype_as_tabletype_const(wasm_importtype_type(types.data[2])), NULL);
    wasm_importtype_vec_delete(&types);
    wasm_extern_t *items[] = {a, a, objects};
    wasm_extern_vec_t imports = WASM_ARRAY_VEC(items);
    wasm_instance_t *provider = wasm_instance_new(store, module, &imports, NULL);
    assert(provider);
    wasm_extern_vec_t exports, linked;
    wasm_instance_exports(provider, &exports);
    wasm_extern_t **p = exports.data;
    wasm_val_t first = WASM_I32_VAL(41), second = WASM_I32_VAL(73);
    assert(!igata_global_set(p[5], &first));
    wasm_foreign_t *object = wasm_foreign_new(store);
    assert(wasm_table_set(p[2], 0, object));
    items[0] = p[2];
    items[1] = p[1];
    items[2] = p[2];
    assert(!wasm_instance_new(store, module, &imports, NULL));
    items[0] = p[0];
    wasm_instance_t *consumer = wasm_instance_new(store, module, &imports, NULL);
    assert(consumer);
    wasm_instance_exports(consumer, &linked);
    wasm_extern_t **c = linked.data;
    assert(!igata_global_set(c[5], &second));
    assert(wasm_table_same(c[3], p[1]) && wasm_table_same(c[4], p[2]));
    assert(read_slot(c[7], 0) == 41 && read_slot(p[8], 0) == 41);
    /* The consumer's active element ran before its public handle existed. */
    assert(read_slot(c[7], 2) == 73 && read_slot(p[8], 2) == 73);
    wasm_ref_t *saved = wasm_table_get(p[0], 2);
    assert(wasm_ref_same(saved, c[6]));
    wasm_ref_delete(saved);
    wasm_val_t value;
    wasm_val_vec_t result = {1, &value}, empty = WASM_EMPTY_VEC;
    assert(!wasm_func_call(c[15], &empty, &result));
    assert(wasm_ref_same(value.of.ref, object));
    wasm_val_delete(&value);
    /* Two disjoint heaps can use the same local slot. Round trips via
       a shared externref table must preserve the allocating instance. */
    wasm_val_t left, right;
    wasm_val_vec_t l = {1, &left}, r = {1, &right}, x = {1, &first}, y = {1, &second};
    assert(!wasm_func_call(p[17], &x, &l));
    assert(!wasm_func_call(c[17], &y, &r));
    assert(!wasm_ref_same(left.of.ref, right.of.ref));
    assert(!wasm_func_call(c[19], &l, &result));
    assert(wasm_ref_same(left.of.ref, value.of.ref));
    wasm_val_delete(&value);
    assert(!wasm_func_call(c[20], &r, &empty));
    wasm_ref_t *ref = wasm_table_get(p[2], 0);
    assert(wasm_ref_same(ref, right.of.ref));
    wasm_ref_delete(ref);
    assert(!wasm_func_call(c[18], &r, &result) && value.of.i32 == 73);
    assert(wasm_table_set(p[2], 0, left.of.ref));
    assert(!wasm_func_call(c[15], &empty, &result));
    assert(wasm_ref_same(value.of.ref, left.of.ref));
    wasm_val_delete(&value);
    wasm_val_delete(&left);
    wasm_val_delete(&right);
    assert(!wasm_func_call(c[9], &empty, &empty));
    assert(read_slot(p[8], 1) == 73 && read_slot(c[7], 1) == 73);
    assert(!wasm_func_call(c[10], &empty, &empty));
    assert(!wasm_func_call(c[12], &empty, &empty));
    assert(read_slot(p[8], 1) == 41 && read_slot(p[8], 2) == 73);
    assert(!wasm_func_call(c[11], &empty, &empty));
    assert(read_slot(p[8], 0) == 73);
    assert(!wasm_func_call(c[13], &empty, &empty));
    assert(read_slot(p[8], 1) == 73);
    assert(!wasm_table_set(p[0], 5, p[6]));
    assert(wasm_table_set(p[0], 0, p[6]));
    assert(read_slot(c[7], 0) == 41);
    assert(!wasm_func_call(c[16], &empty, &empty));
    assert(read_slot(p[8], 0) == 73);
    assert(!wasm_func_call(c[14], &empty, &result) && value.of.i32 == 3);
    assert(read_slot(p[8], 3) == 73);
    assert(wasm_table_size(c[3]) == 4 && !wasm_table_grow(p[0], 1, NULL));
    assert(wasm_table_grow(c[2], 1, object));
    assert(!wasm_table_grow(p[2], 1, object));
    wasm_table_delete(a);
    wasm_table_delete(objects);
    wasm_foreign_delete(object);
    wasm_extern_vec_delete(&linked);
    wasm_instance_delete(consumer);
    assert(read_slot(p[8], 3) == 73);
    wasm_extern_vec_delete(&exports);
    wasm_instance_delete(provider);
    wasm_module_delete(module);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
}
