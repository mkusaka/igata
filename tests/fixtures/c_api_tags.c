#include <wasm.h>
#include <assert.h>

static wasm_trap_t *raise_tag(void *env, const wasm_val_vec_t *args, wasm_val_vec_t *out) {
    assert(!args->size && !out->size);
    return igata_throw((wasm_tag_t *)env);
}
int main(void) {
    wasm_engine_t *engine = wasm_engine_new();
    wasm_store_t *store = wasm_store_new(engine);
    wasm_module_t *module = igata_module_new(store);
    wasm_importtype_vec_t types;
    wasm_module_imports(module, &types);
    assert(types.size == 4);
    const wasm_tagtype_t *unit = wasm_externtype_as_tagtype_const(wasm_importtype_type(types.data[0]));
    const wasm_tagtype_t *param = wasm_externtype_as_tagtype_const(wasm_importtype_type(types.data[3]));
    wasm_tag_t *left = igata_tag_new(store, unit);
    wasm_tag_t *right = igata_tag_new(store, unit);
    wasm_tag_t *payload = igata_tag_new(store, param);
    const wasm_functype_t *sig = wasm_externtype_as_functype_const(wasm_importtype_type(types.data[1]));
    wasm_func_t *host = wasm_func_new_with_env(store, sig, raise_tag, left, NULL);
    wasm_importtype_vec_delete(&types);
    wasm_extern_t *items[] = {left, host, right, left};
    wasm_extern_vec_t imports = WASM_ARRAY_VEC(items);
    wasm_trap_t *trap = NULL;
    assert(!wasm_instance_new(store, module, &imports, &trap) && trap);
    wasm_trap_delete(trap);
    items[3] = payload;
    for (int alias = 0; alias < 2; ++alias) {
        items[2] = alias ? left : right;
        wasm_instance_t *vm = wasm_instance_new(store, module, &imports, &trap);
        assert(vm && !trap);
        wasm_extern_vec_t exports;
        wasm_instance_exports(vm, &exports);
        wasm_extern_t **e = exports.data;
        assert(wasm_tag_same(e[0], left) && wasm_tag_same(e[1], items[2]));
        assert(wasm_tag_same(e[0], e[1]) == alias);
        wasm_tagtype_t *copy = wasm_tag_type(e[2]);
        assert(wasm_functype_params(wasm_tagtype_functype(copy))->size == 1);
        wasm_tagtype_delete(copy);
        wasm_val_t v;
        wasm_val_vec_t result = {1, &v}, empty = WASM_EMPTY_VEC;
        assert(!wasm_func_call(e[3], &empty, &result) && v.of.i32 == alias);
        assert(!wasm_func_call(e[4], &empty, &result) && v.of.i32 == alias);
        assert(!wasm_func_call(e[5], &empty, &result) && v.of.i32 == 42);
        wasm_extern_vec_delete(&exports);
        wasm_instance_delete(vm);
    }
    wasm_func_delete(host);
    wasm_tag_delete(left);
    wasm_tag_delete(right);
    wasm_tag_delete(payload);
    wasm_module_delete(module);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
}
