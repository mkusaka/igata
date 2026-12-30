#include <wasm.h>
#include <assert.h>

static wasm_trap_t *add(void *ctx, const wasm_val_vec_t *args, wasm_val_vec_t *out) {
    out->data[0] = WASM_I32_VAL(args->data[0].of.i32 + *(int *)ctx);
    return NULL;
}
static wasm_trap_t *identity(const wasm_val_vec_t *args, wasm_val_vec_t *out) {
    wasm_val_copy(out->data, args->data);
    return NULL;
}
static void drop(void *ctx) { *(int *)ctx = -1; }

int main(void) {
    int x = 2, y = 3;
    wasm_engine_t *engine = wasm_engine_new();
    wasm_store_t *store = wasm_store_new(engine), *outside = wasm_store_new(engine);
    wasm_module_t *module = igata_module_new(store);
    wasm_functype_t *sig = wasm_functype_new_1_1(wasm_valtype_new_i32(), wasm_valtype_new_i32());
    wasm_func_t *two = wasm_func_new_with_env(store, sig, add, &x, drop);
    wasm_func_t *three = wasm_func_new_with_env(store, sig, add, &y, drop);
    wasm_func_t *foreign = wasm_func_new(outside, sig, identity);
    wasm_functype_delete(sig);
    sig = wasm_functype_new_1_1(wasm_valtype_new_i64(), wasm_valtype_new_i64());
    wasm_func_t *longfn = wasm_func_new(store, sig, identity);
    wasm_functype_delete(sig);
    sig = wasm_functype_new_1_1(wasm_valtype_new(IGATA_V128), wasm_valtype_new(IGATA_V128));
    wasm_func_t *vector = wasm_func_new(store, sig, identity);
    wasm_functype_delete(sig);
    wasm_importtype_vec_t types;
    wasm_module_imports(module, &types);
    assert(types.size == 2);
    const wasm_globaltype_t *gt = wasm_externtype_as_globaltype_const(wasm_importtype_type(types.data[0]));
    const wasm_tabletype_t *tt = wasm_externtype_as_tabletype_const(wasm_importtype_type(types.data[1]));
    wasm_val_t seed = igata_ref_value(WASM_FUNCREF, wasm_func_as_ref(two));
    wasm_global_t *g = wasm_global_new(store, gt, &seed);
    wasm_table_t *table = wasm_table_new(store, tt, wasm_func_as_ref(three));
    assert(g && table);
    assert(!wasm_table_set(table, 1, foreign));
    assert(wasm_table_set(table, 1, longfn));
    wasm_ref_t *opaque = wasm_table_get(table, 1);
    assert(wasm_ref_same(opaque, longfn));
    wasm_ref_delete(opaque);
    wasm_importtype_vec_delete(&types);
    wasm_extern_t *items[] = {g, table};
    wasm_extern_vec_t imports = WASM_ARRAY_VEC(items);
    wasm_instance_t *vm = wasm_instance_new(store, module, &imports, NULL);
    assert(vm);
    wasm_extern_vec_t ex;
    wasm_instance_exports(vm, &ex);
    assert(ex.size == 7);
    wasm_val_t out, values[] = {WASM_I32_VAL(40), WASM_I32_VAL(0)};
    wasm_val_vec_t args = WASM_ARRAY_VEC(values), result = {1, &out};
    assert(!wasm_func_call(ex.data[0], &args, &result) && out.of.i32 == 43);
    values[1] = WASM_I32_VAL(1);
    wasm_trap_t *trap = wasm_func_call(ex.data[0], &args, &result);
    assert(trap && trap->code == 19);
    wasm_trap_delete(trap);
    values[1] = seed;
    assert(!wasm_func_call(ex.data[1], &args, &result) && out.of.i32 == 42);
    assert(!igata_global_set(ex.data[5], &seed));
    wasm_global_get(ex.data[5], &out);
    assert(wasm_ref_same(out.of.ref, two));
    wasm_val_delete(&out);
    assert(wasm_table_set(ex.data[6], 0, three));
    wasm_ref_t *read = wasm_table_get(ex.data[6], 0);
    assert(wasm_ref_same(read, three));
    wasm_ref_delete(read);
    wasm_val_vec_t ref = {1, &seed};
    assert(!wasm_func_call(ex.data[3], &ref, &result) && wasm_ref_same(out.of.ref, two));
    wasm_val_delete(&out);
    values[0] = igata_v128(17, 42);
    values[1] = igata_ref_value(WASM_FUNCREF, vector);
    assert(!wasm_func_call(ex.data[4], &args, &result));
    assert(out.of.v128.lo == 17 && out.of.v128.hi == 42);
    wasm_func_delete(vector);
    wasm_func_delete(longfn);
    wasm_func_delete(three);
    wasm_func_delete(two);
    values[0] = WASM_I32_VAL(40);
    args.size = 1;
    assert(!wasm_func_call(ex.data[2], &args, &result) && out.of.i32 == 42);
    wasm_extern_vec_delete(&ex);
    wasm_instance_delete(vm);
    wasm_global_delete(g);
    wasm_table_delete(table);
    wasm_module_delete(module);
    wasm_func_delete(foreign);
    wasm_store_delete(outside);
    assert(x == 2 && y == 3);
    wasm_store_delete(store);
    assert(x == -1 && y == -1);
    wasm_engine_delete(engine);
    return 0;
}
