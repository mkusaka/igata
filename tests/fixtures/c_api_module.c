#include <wasm.h>
#include <assert.h>
#include <stdio.h>

static wasm_trap_t *twice(const wasm_val_vec_t *args, wasm_val_vec_t *results) {
    results->data[0] = WASM_I32_VAL(2 * args->data[0].of.i32);
    return NULL;
}
static wasm_trap_t *plus(void *ctx, const wasm_val_vec_t *args, wasm_val_vec_t *results) {
    results->data[0] = WASM_I32_VAL(*(int *)ctx + args->data[0].of.i32);
    return NULL;
}
static void finish(void *ctx) { ++*(int *)ctx; }

int main(int argc, char **argv) {
    assert(argc == 2);
    FILE *f = fopen(argv[1], "rb");
    assert(f && !fseek(f, 0, SEEK_END));
    size_t n = (size_t)ftell(f);
    rewind(f);
    wasm_byte_vec_t bytes;
    wasm_byte_vec_new_uninitialized(&bytes, n);
    assert(fread(bytes.data, 1, n, f) == n);
    fclose(f);

    wasm_config_t *config = wasm_config_new();
    wasm_engine_t *engine = wasm_engine_new_with_config(config);
    wasm_store_t *store = wasm_store_new(engine);
    assert(wasm_module_validate(store, &bytes));
    wasm_module_t *m = wasm_module_new(store, &bytes);
    assert(m);
    bytes.data[0] ^= 1;
    assert(!wasm_module_new(store, &bytes));
    wasm_byte_vec_delete(&bytes);
    wasm_module_serialize(m, &bytes);
    assert(bytes.size < n);
    wasm_byte_vec_t extended;
    wasm_byte_vec_new_uninitialized(&extended, bytes.size + 8);
    memcpy(extended.data, bytes.data, bytes.size);
    uint8_t *custom = (uint8_t *)extended.data + bytes.size;
    const uint8_t section[] = {0, 6, 4, 0xf0, 0x90, 0x80, 0x80, 0xff};
    memcpy(custom, section, sizeof section);
    assert(wasm_module_validate(store, &extended));
    custom[4] = 0x80;
    assert(!wasm_module_validate(store, &extended));
    custom[2] = 6;
    assert(!wasm_module_validate(store, &extended));
    custom[2] = 0;
    assert(wasm_module_validate(store, &extended));
    custom[1] = 0;
    assert(!wasm_module_validate(store, &extended));
    custom[1] = 6;
    memset(custom + 2, 0x80, 5);
    assert(!wasm_module_validate(store, &extended));
    wasm_byte_vec_delete(&extended);
    wasm_module_t *copy = wasm_module_deserialize(store, &bytes);
    assert(copy);
    wasm_module_delete(copy);
    bytes.data[bytes.size - 1] ^= 1;
    assert(!wasm_module_validate(store, &bytes));
    wasm_byte_vec_delete(&bytes);
    wasm_shared_module_t *shared = wasm_module_share(m);
    wasm_store_t *other = wasm_store_new(engine);
    copy = wasm_module_obtain(other, shared);
    assert(copy);
    wasm_shared_module_delete(shared);

    int offset = 2;
    wasm_importtype_vec_t imports_meta, retained;
    wasm_module_imports(m, &imports_meta);
    wasm_importtype_vec_copy(&retained, &imports_meta);
    wasm_importtype_vec_delete(&imports_meta);
    assert(retained.size == 2);
    const wasm_name_t *module = wasm_importtype_module(retained.data[0]);
    const wasm_name_t *name = wasm_importtype_name(retained.data[1]);
    assert(module->size == 4 && !memcmp(module->data, "math", 4));
    assert(name->size == 4 && !memcmp(name->data, "plus", 4));
    const wasm_externtype_t *first_type = wasm_importtype_type(retained.data[0]);
    assert(!wasm_externtype_as_tabletype_const(first_type));
    wasm_functype_t *sig = wasm_functype_copy(wasm_externtype_as_functype_const(first_type));
    wasm_importtype_vec_delete(&retained);
    assert(wasm_functype_params(sig)->size == 1 && wasm_functype_results(sig)->size == 1);
    wasm_func_t *first = wasm_func_new(store, sig, twice);
    wasm_func_t *second = wasm_func_new_with_env(store, sig, plus, &offset, finish);
    wasm_functype_delete(sig);
    wasm_val_t inputs[] = {WASM_I32_VAL(20)}, outputs[1];
    wasm_val_vec_t args = WASM_ARRAY_VEC(inputs), results = WASM_ARRAY_VEC(outputs);
    assert(!wasm_func_call(first, &args, &results) && outputs[0].of.i32 == 40);
    wasm_extern_t *methods[] = {wasm_func_as_extern(first), wasm_func_as_extern(second)};
    wasm_extern_vec_t imports = WASM_ARRAY_VEC(methods);
    wasm_trap_t *trap = NULL;
    assert(!wasm_instance_new(other, copy, &imports, &trap) && trap);
    wasm_trap_delete(trap);
    wasm_module_delete(copy);
    wasm_store_delete(other);
    wasm_instance_t *vm = wasm_instance_new(store, m, &imports, &trap);
    assert(vm && !trap);
    wasm_func_delete(first);
    wasm_func_delete(second);
    wasm_module_delete(m);
    assert(offset == 2);
    wasm_extern_vec_t exports;
    wasm_instance_exports(vm, &exports);
    assert(exports.size == 1);
    wasm_instance_t *temporary = wasm_instance_copy(vm);
    assert(wasm_instance_same(vm, temporary));
    wasm_instance_set_host_info(vm, &offset);
    wasm_ref_t *identity = wasm_ref_copy(wasm_instance_as_ref(vm));
    assert(wasm_ref_as_instance(identity) == vm && !wasm_ref_as_extern(identity));
    assert(wasm_instance_get_host_info(temporary) == &offset);
    wasm_instance_delete(vm);
    wasm_instance_delete(temporary);
    wasm_ref_delete(identity);
    wasm_func_t *run = wasm_func_copy(wasm_extern_as_func(exports.data[0]));
    wasm_extern_vec_delete(&exports);
    assert(offset == 2);
    assert(!wasm_func_call(run, &args, &results) && outputs[0].of.i32 == 42);
    wasm_func_delete(run);
    assert(offset == 3);
    wasm_message_t text, out;
    wasm_name_new_from_string_nt(&text, "callback refused");
    trap = wasm_trap_new(store, &text);
    wasm_name_delete(&text);
    wasm_trap_message(trap, &out);
    assert(!strcmp(out.data, "callback refused"));
    wasm_name_delete(&out);
    wasm_trap_delete(trap);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
}
