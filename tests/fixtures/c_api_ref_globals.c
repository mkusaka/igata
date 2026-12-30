#include <wasm.h>
#include <assert.h>

static wasm_global_t *make(wasm_store_t *store, wasm_importtype_t *slot, wasm_val_t value) {
    const wasm_globaltype_t *type = wasm_externtype_as_globaltype_const(wasm_importtype_type(slot));
    wasm_global_t *g = wasm_global_new(store, type, &value);
    assert(g);
    return g;
}
int main(void) {
    wasm_engine_t *engine = wasm_engine_new();
    wasm_store_t *store = wasm_store_new(engine);
    wasm_module_t *module = igata_module_new(store);
    wasm_importtype_vec_t types;
    wasm_module_imports(module, &types);
    assert(types.size == 4);
    wasm_foreign_t *a = wasm_foreign_new(store), *b = wasm_foreign_new(store);
    wasm_val_t nullfn = igata_ref_value(WASM_FUNCREF, NULL);
    wasm_global_t *f = make(store, types.data[0], nullfn);
    wasm_global_t *ext = make(store, types.data[2], WASM_REF_VAL(a));
    wasm_global_t *fixed = make(store, types.data[3], nullfn);
    wasm_store_t *wrong = wasm_store_new(engine);
    wasm_global_t *wrong_cell = make(wrong, types.data[0], nullfn);
    wasm_foreign_t *foreign_object = wasm_foreign_new(wrong);
    wasm_val_t bad = WASM_REF_VAL(foreign_object);
    assert(igata_global_set(ext, &bad));
    assert(!wasm_global_new(store,
        wasm_externtype_as_globaltype_const(wasm_importtype_type(types.data[2])), &bad));
    wasm_extern_t *items[] = {f, f, ext, fixed};
    wasm_extern_vec_t imports = WASM_ARRAY_VEC(items);
    items[1] = wrong_cell;
    assert(!wasm_instance_new(store, module, &imports, NULL));
    items[1] = f;
    wasm_instance_t *vm = wasm_instance_new(store, module, &imports, NULL);
    assert(vm);
    wasm_instance_t *peer = wasm_instance_new(store, module, &imports, NULL);
    assert(peer);
    wasm_extern_vec_t linked;
    wasm_instance_exports(peer, &linked);
    wasm_extern_vec_t exports;
    wasm_instance_exports(vm, &exports);
    assert(exports.size == 6 && wasm_global_same(f, exports.data[4]));
    wasm_val_t foreign = WASM_REF_VAL(b), out, other;
    wasm_val_vec_t args = {1, &foreign}, result = {1, &out}, empty = {0, NULL};
    assert(!wasm_func_call(exports.data[0], &empty, &result) && out.of.i32 == 1);
    assert(!wasm_func_call(linked.data[5], &empty, &result) && out.of.i32 == 42);
    wasm_global_get(f, &other);
    assert(other.kind == WASM_FUNCREF && other.of.ref);
    assert(!wasm_func_call(exports.data[1], &empty, &result));
    assert(wasm_ref_same(out.of.ref, other.of.ref));
    wasm_val_delete(&out);
    assert(!wasm_func_call(wasm_ref_as_func(other.of.ref), &empty, &result) && out.of.i32 == 42);
    wasm_val_delete(&other);
    other = igata_ref_value(WASM_FUNCREF, wasm_func_as_ref(exports.data[3]));
    assert(igata_global_set(wrong_cell, &other));
    wasm_global_t *initialized = make(store, types.data[0], other);
    wasm_global_get(initialized, &out);
    assert(wasm_ref_same(out.of.ref, other.of.ref));
    wasm_val_delete(&out);
    wasm_global_delete(initialized);
    wasm_importtype_vec_delete(&types);
    assert(!igata_global_set(f, &other));
    /* A host write of the receiver's own export recovers its local ID,
       avoiding a recursive callback into its already active instance. */
    assert(!wasm_func_call(exports.data[5], &empty, &result) && out.of.i32 == 17);
    assert(!wasm_func_call(linked.data[5], &empty, &result) && out.of.i32 == 17);
    assert(!wasm_func_call(exports.data[1], &empty, &result) && wasm_ref_same(out.of.ref, other.of.ref));
    wasm_val_delete(&out);
    assert(!wasm_func_call(exports.data[2], &args, &result) && wasm_ref_same(out.of.ref, a));
    wasm_val_delete(&out);
    wasm_global_get(ext, &out);
    assert(wasm_ref_same(out.of.ref, b));
    wasm_val_delete(&out);
    wasm_extern_vec_delete(&exports);
    wasm_instance_delete(vm);
    assert(!wasm_func_call(linked.data[5], &empty, &result) && out.of.i32 == 17);
    wasm_extern_vec_delete(&linked);
    wasm_instance_delete(peer);
    assert(!igata_global_set(f, &nullfn));
    vm = wasm_instance_new(store, module, &imports, NULL);
    assert(vm);
    wasm_instance_delete(vm);
    wasm_global_delete(f);
    wasm_global_delete(ext);
    wasm_global_delete(fixed);
    wasm_foreign_delete(a);
    wasm_foreign_delete(b);
    wasm_module_delete(module);
    wasm_foreign_delete(foreign_object);
    wasm_global_delete(wrong_cell);
    wasm_store_delete(wrong);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
    return 0;
}
