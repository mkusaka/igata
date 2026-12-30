#include <wasm.h>
#include <assert.h>
#include <pthread.h>

static wasm_trap_t *get(const wasm_val_vec_t *args, wasm_val_vec_t *out) {
    assert(args->size == 0 && out->size == 1);
    out->data[0] = WASM_I32_VAL(99);
    return NULL;
}
static void *increment(void *ptr) {
    wasm_func_t *add = (wasm_func_t *)ptr;
    wasm_val_t out;
    wasm_val_vec_t empty = {0, NULL}, result = {1, &out};
    for (int i = 0; i < 4096; ++i)
        assert(!wasm_func_call(add, &empty, &result));
    return NULL;
}
int main(void) {
    wasm_engine_t *engine = wasm_engine_new();
    wasm_store_t *store = wasm_store_new(engine);
    wasm_module_t *module = igata_module_new(store);
    wasm_importtype_vec_t types;
    wasm_module_imports(module, &types);
    assert(types.size == 3);
    const wasm_globaltype_t *shared = wasm_externtype_as_globaltype_const(wasm_importtype_type(types.data[0]));
    const wasm_globaltype_t *constant = wasm_externtype_as_globaltype_const(wasm_importtype_type(types.data[2]));
    assert(igata_globaltype_is_shared(shared) && !igata_globaltype_is_shared(constant));
    wasm_globaltype_t *plain = wasm_globaltype_new(wasm_valtype_new(WASM_I32), WASM_VAR);
    wasm_foreign_t *obj = wasm_foreign_new(store);
    wasm_val_t zero = WASM_I32_VAL(0), init = WASM_REF_VAL(obj);
    wasm_global_t *cell = wasm_global_new(store, shared, &zero);
    wasm_global_t *bad = wasm_global_new(store, plain, &zero);
    wasm_global_t *seed = wasm_global_new(store, constant, &init);
    wasm_globaltype_delete(plain);
    wasm_importtype_vec_delete(&types);
    wasm_extern_t *items[] = {cell, bad, seed};
    wasm_extern_vec_t imports = WASM_ARRAY_VEC(items);
    assert(!wasm_instance_new(store, module, &imports, NULL));
    items[1] = cell;
    wasm_instance_t *a = wasm_instance_new(store, module, &imports, NULL);
    wasm_instance_t *b = wasm_instance_new(store, module, &imports, NULL);
    assert(a && b);
    wasm_extern_vec_t left, right;
    wasm_instance_exports(a, &left);
    wasm_instance_exports(b, &right);
    pthread_t worker;
    assert(!pthread_create(&worker, NULL, increment, left.data[0]));
    increment(right.data[0]);
    assert(!pthread_join(worker, NULL));
    wasm_val_t out, args[] = {WASM_I32_VAL(8192), WASM_I32_VAL(35)};
    wasm_val_vec_t input = WASM_ARRAY_VEC(args), result = {1, &out}, empty = {0, NULL};
    assert(!wasm_func_call(left.data[1], &empty, &result) && out.of.i32 == 8192);
    assert(!wasm_func_call(right.data[2], &input, &result) && out.of.i32 == 8192);
    assert(!wasm_func_call(left.data[3], &empty, &result) && out.of.i32 == 35);
    wasm_global_get(right.data[5], &out);
    assert(out.of.i32 == 42);
    assert(!wasm_func_call(left.data[4], &empty, &result) && wasm_ref_same(out.of.ref, obj));
    wasm_val_delete(&out);
    wasm_functype_t *sig = wasm_functype_new_0_1(wasm_valtype_new_i32());
    wasm_func_t *native = wasm_func_new(store, sig, get);
    wasm_val_t fn = igata_ref_value(WASM_FUNCREF, native);
    wasm_val_vec_t arg = {1, &fn};
    assert(!wasm_func_call(left.data[6], &arg, &result) && out.of.i32 == 99);
    wasm_func_delete(native);
    wasm_functype_delete(sig);
    assert(!wasm_func_call(left.data[7], &empty, &result));
    wasm_func_t *created = wasm_ref_as_func(out.of.ref);
    assert(created && !wasm_func_param_arity(created) && wasm_func_result_arity(created) == 1);
    wasm_functype_t *shape = wasm_func_type(created);
    assert(shape && wasm_functype_results(shape)->data[0]->kind == WASM_I32);
    wasm_functype_delete(shape);
    assert(!igata_memory_write(a, 2, 1, 19).error);
    wasm_extern_vec_delete(&left);
    wasm_extern_vec_delete(&right);
    wasm_instance_delete(a);
    wasm_instance_delete(b);
    assert(!wasm_func_call(created, &empty, &result) && out.of.i32 == 42);
    wasm_global_get(cell, &out);
    assert(out.of.i32 == 49);
    wasm_func_delete(created);
    wasm_global_delete(cell);
    wasm_global_delete(bad);
    wasm_global_delete(seed);
    wasm_foreign_delete(obj);
    wasm_module_delete(module);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
    return 0;
}
