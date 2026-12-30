#include <wasm.h>
#include <assert.h>

static wasm_trap_t *plus(void *ctx, const wasm_val_vec_t *args, wasm_val_vec_t *out) {
    out->data[0] = WASM_I32_VAL(args->data[0].of.i32 + *(int *)ctx);
    return NULL;
}
static void finish(void *ctx) { *(int *)ctx = 0; }
static wasm_instance_t *bind_one(wasm_store_t *store, wasm_module_t *module, wasm_func_t *f) {
    wasm_extern_vec_t imports = {1, &f};
    return wasm_instance_new(store, module, &imports, NULL);
}

int main(void) {
    int delta = 3;
    wasm_engine_t *engine = wasm_engine_new();
    wasm_store_t *store = wasm_store_new(engine);
    wasm_module_t *module = igata_module_new(store);
    wasm_functype_t *sig = wasm_functype_new_1_1(wasm_valtype_new_i32(), wasm_valtype_new_i32());
    wasm_func_t *native = wasm_func_new_with_env(store, sig, plus, &delta, finish);
    wasm_functype_delete(sig);
    wasm_instance_t *a = bind_one(store, module, native);
    assert(a);
    wasm_extern_vec_t provider, consumer;
    wasm_instance_exports(a, &provider);
    assert(provider.size == 8 && wasm_func_same(provider.data[0], native));
    wasm_func_delete(native);
    assert(!bind_one(store, module, provider.data[2]));
    wasm_instance_t *b = bind_one(store, module, provider.data[1]);
    assert(b);
    wasm_instance_exports(b, &consumer);
    assert(wasm_func_same(consumer.data[0], provider.data[1]));
    wasm_val_t args[] = {WASM_I32_VAL(37), igata_ref_value(WASM_FUNCREF, provider.data[1])}, out;
    wasm_val_vec_t result = {1, &out}, empty = {0, NULL}, pair = WASM_ARRAY_VEC(args), arg = {1, args};
    assert(!wasm_func_call(consumer.data[2], &empty, &result));
    assert(wasm_ref_same(out.of.ref, provider.data[1]));
    wasm_val_delete(&out);
    assert(!wasm_func_call(consumer.data[3], &pair, &result) && out.of.i32 == 41);
    wasm_instance_t *c = bind_one(store, module, provider.data[4]);
    assert(c);
    wasm_func_t *run = igata_find(c, "run", 3);
    wasm_trap_t *trap = wasm_func_call(run, &arg, &result);
    assert(trap && trap->code == 5);
    wasm_frame_vec_t trace;
    wasm_trap_trace(trap, &trace);
    wasm_trap_delete(trap);
    assert(trace.size == 2);
    assert(wasm_frame_instance(trace.data[0]) == a && wasm_frame_func_index(trace.data[0]) == 4);
    assert(wasm_frame_instance(trace.data[1]) == c && wasm_frame_func_index(trace.data[1]) == 1);
    wasm_frame_vec_delete(&trace);
    wasm_func_delete(run);
    wasm_instance_delete(c);
    wasm_extern_vec_delete(&provider);
    wasm_instance_delete(a);
    wasm_instance_delete(b);
    assert(!wasm_func_call(consumer.data[1], &arg, &result) && out.of.i32 == 42);
    assert(delta == 3);
    wasm_extern_vec_delete(&consumer);
    assert(delta == 0);
    /* No matching positional import. The first conversion registers
       a store token, so a table still calls the original provider after
       both its export handles and its public instance handle are gone. */
    delta = 4;
    sig = wasm_functype_new_1_1(wasm_valtype_new_i32(), wasm_valtype_new_i32());
    native = wasm_func_new_with_env(store, sig, plus, &delta, finish);
    wasm_functype_delete(sig);
    a = bind_one(store, module, native);
    b = bind_one(store, module, native);
    wasm_func_delete(native);
    assert(a && b);
    wasm_instance_exports(a, &provider);
    wasm_instance_exports(b, &consumer);
    args[1] = igata_ref_value(WASM_FUNCREF, provider.data[1]);
    wasm_val_vec_t one = {1, args + 1};
    assert(!wasm_func_call(consumer.data[3], &pair, &result) && out.of.i32 == 42);
    assert(!wasm_func_call(consumer.data[5], &one, &empty));
    assert(!wasm_func_call(consumer.data[6], &empty, &result));
    assert(wasm_ref_same(out.of.ref, provider.data[1]));
    wasm_val_delete(&out);
    args[1] = igata_ref_value(WASM_FUNCREF, provider.data[2]);
    trap = wasm_func_call(consumer.data[3], &pair, &result);
    assert(trap);
    wasm_trap_delete(trap);
    wasm_extern_vec_delete(&provider);
    wasm_instance_delete(a);
    assert(!wasm_func_call(consumer.data[7], &arg, &result) && out.of.i32 == 42);
    wasm_extern_vec_delete(&consumer);
    wasm_instance_delete(b);
    assert(delta == 4);
    wasm_module_delete(module);
    wasm_store_delete(store);
    assert(delta == 0);
    wasm_engine_delete(engine);
    return 0;
}
