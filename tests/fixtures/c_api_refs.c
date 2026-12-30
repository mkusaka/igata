#include "wasm.h"
#include <assert.h>

static wasm_trap_t *echo(const wasm_val_vec_t *args, wasm_val_vec_t *out) {
    assert(args->size == 1 && args->data[0].kind == WASM_FUNCREF);
    wasm_val_copy(out->data, args->data);
    return NULL;
}

int main(void) {
    wasm_engine_t *engine = wasm_engine_new();
    wasm_store_t *store = wasm_store_new(engine);
    wasm_module_t *module = igata_module_new(store);
    wasm_functype_t *sig = wasm_functype_new_1_1(wasm_valtype_new_funcref(), wasm_valtype_new_funcref());
    wasm_func_t *host = wasm_func_new(store, sig, echo);
    wasm_functype_delete(sig);
    wasm_extern_t *items[] = {wasm_func_as_extern(host)};
    wasm_extern_vec_t imports = WASM_ARRAY_VEC(items);
    wasm_instance_t *vm = wasm_instance_new(store, module, &imports, NULL);
    assert(vm);
    wasm_func_delete(host);
    wasm_module_delete(module);
    wasm_extern_vec_t exports;
    wasm_instance_exports(vm, &exports);
    wasm_global_t *slot = wasm_extern_as_global(exports.data[0]);
    wasm_table_t *table = wasm_extern_as_table(exports.data[1]);
    wasm_func_t *target = wasm_extern_as_func(exports.data[2]);
    wasm_func_t *both = wasm_extern_as_func(exports.data[3]);
    wasm_val_t initial;
    wasm_global_get(slot, &initial);
    assert(initial.kind == WASM_FUNCREF && wasm_ref_same(initial.of.ref, wasm_func_as_ref(target)));
    assert(wasm_table_set(table, 0, initial.of.ref));
    wasm_val_delete(&initial);
    wasm_val_t args[] = {igata_ref_value(WASM_FUNCREF, wasm_table_get(table, 0)), WASM_INIT_VAL};
    wasm_val_vec_t input = WASM_ARRAY_VEC(args);
    wasm_val_vec_t output, copy;
    wasm_val_vec_new_uninitialized(&output, 2);
    assert(!wasm_func_call(both, &input, &output));
    wasm_val_delete(&args[0]);
    wasm_val_vec_copy(&copy, &output);
    wasm_val_vec_delete(&output);
    assert(copy.size == 2 && copy.data[0].kind == WASM_EXTERNREF && !copy.data[0].of.ref);
    wasm_func_t *again = wasm_ref_as_func(copy.data[1].of.ref);
    assert(again && wasm_func_same(target, again));
    wasm_val_vec_t empty = WASM_EMPTY_VEC;
    wasm_val_t value;
    wasm_val_vec_t one = {1, &value};
    assert(!wasm_func_call(again, &empty, &one) && value.of.i32 == 42);
    wasm_val_vec_delete(&copy);
    wasm_global_set(slot, &args[0]);
    assert(!wasm_func_call(exports.data[4], &empty, &one) && value.of.i32 == 1);
    wasm_val_vec_new_uninitialized(&output, 2);
    assert(!wasm_func_call(both, &input, &output) && !output.data[1].of.ref);
    args[1] = WASM_REF_VAL(wasm_func_as_ref(target));
    wasm_trap_t *trap = wasm_func_call(both, &input, &output);
    assert(trap);
    wasm_trap_delete(trap);
    wasm_val_vec_delete(&output);
    wasm_ref_t *held = wasm_table_get(table, 0);
    assert(wasm_ref_as_table(wasm_table_as_ref(table)) == table);
    assert(!wasm_ref_same(wasm_global_as_ref(slot), wasm_table_as_ref(table)));
    wasm_extern_vec_delete(&exports);
    wasm_instance_delete(vm);
    assert(!wasm_func_call(wasm_ref_as_func(held), &empty, &one) && value.of.i32 == 42);
    wasm_ref_delete(held);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
}
