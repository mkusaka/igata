#include <wasm.h>
#include <assert.h>

static void finish(void *p) { ++*(int *)p; }
static wasm_trap_t *echo(const wasm_val_vec_t *args, wasm_val_vec_t *results) {
    wasm_foreign_t *obj = wasm_ref_as_foreign(args->data[0].of.ref);
    assert(obj && wasm_foreign_get_host_info(obj));
    wasm_val_copy(results->data, args->data);
    return NULL;
}
int main(void) {
    wasm_engine_t *engine = wasm_engine_new();
    wasm_store_t *store = wasm_store_new(engine);
    wasm_store_t *other = wasm_store_new(engine);
    int first = 1, second = 2, old = 3;
    wasm_foreign_t *a = wasm_foreign_new(store), *b = wasm_foreign_new(store), *outside = wasm_foreign_new(other);
    assert(!wasm_foreign_same(a, b));
    wasm_foreign_set_host_info_with_finalizer(a, &old, finish);
    wasm_foreign_set_host_info_with_finalizer(a, &first, finish);
    assert(old == 4);
    wasm_foreign_set_host_info_with_finalizer(b, &second, finish);
    wasm_module_t *module = igata_module_new(store);
    wasm_importtype_vec_t types;
    wasm_module_imports(module, &types);
    assert(types.size == 3);
    const wasm_globaltype_t *gt = wasm_externtype_as_globaltype_const(wasm_importtype_type(types.data[0]));
    const wasm_functype_t *ft = wasm_externtype_as_functype_const(wasm_importtype_type(types.data[1]));
    const wasm_tabletype_t *tt = wasm_externtype_as_tabletype_const(wasm_importtype_type(types.data[2]));
    wasm_val_t init = WASM_REF_VAL(wasm_foreign_as_ref(a));
    wasm_global_t *seed = wasm_global_new(store, gt, &init);
    wasm_func_t *host = wasm_func_new(store, ft, echo);
    wasm_table_t *table = wasm_table_new(store, tt, wasm_foreign_as_ref(b));
    wasm_importtype_vec_delete(&types);
    assert(seed && host && table);
    assert(!wasm_table_set(table, 0, wasm_foreign_as_ref(outside)));
    wasm_foreign_delete(a);
    wasm_extern_t *items[] = {seed, host, table};
    wasm_extern_vec_t imports = WASM_ARRAY_VEC(items);
    wasm_instance_t *vm = wasm_instance_new(store, module, &imports, NULL);
    assert(vm);
    wasm_extern_vec_t exports;
    wasm_instance_exports(vm, &exports);
    assert(exports.size == 3);
    wasm_global_t *saved = wasm_extern_as_global(exports.data[0]);
    wasm_func_t *run = wasm_extern_as_func(exports.data[1]);
    wasm_func_set_host_info(run, &old);
    wasm_func_t *copy = wasm_func_copy(run);
    assert(wasm_ref_get_host_info(wasm_func_as_ref(copy)) == &old);
    assert(!wasm_ref_as_foreign(wasm_func_as_ref(copy)));
    wasm_func_delete(copy);
    wasm_val_t val = WASM_REF_VAL(outside), out;
    wasm_val_vec_t input = {1, &val}, output = {1, &out};
    wasm_trap_t *trap = wasm_func_call(run, &input, &output);
    assert(trap && trap->code == 2);
    wasm_trap_delete(trap);
    val = WASM_REF_VAL(b);
    assert(!wasm_func_call(run, &input, &output));
    assert(wasm_ref_get_host_info(out.of.ref) == &first);
    wasm_val_delete(&out);
    assert(!wasm_func_call(exports.data[2], &input, &output));
    assert(wasm_ref_same(out.of.ref, b));
    wasm_val_delete(&out);
    wasm_foreign_delete(b);
    wasm_global_get(saved, &out);
    assert(wasm_ref_get_host_info(out.of.ref) == &second);
    wasm_val_delete(&out);
    wasm_extern_vec_delete(&exports);
    wasm_instance_delete(vm);
    wasm_table_delete(table);
    wasm_func_delete(host);
    wasm_global_delete(seed);
    wasm_module_delete(module);
    assert(first == 1 && second == 2);
    wasm_store_delete(store);
    assert(first == 2 && second == 3);
    wasm_foreign_delete(outside);
    wasm_store_delete(other);
    wasm_engine_delete(engine);
}
