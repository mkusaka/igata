#include "igata.h"
#include <assert.h>
#include <math.h>

static void expect(wasm_trap_t *trap, const char *message) {
    assert(trap);
    wasm_message_t text;
    wasm_trap_message(trap, &text);
    assert(text.size == strlen(message) + 1 && !strcmp(text.data, message));
    wasm_byte_vec_delete(&text);
    wasm_trap_delete(trap);
}

int main(void) {
    wasm_trap_t *trap = NULL;
    wasm_instance_t *vm = igata_instance_new(1000000, &trap);
    assert(vm && !trap);
    assert(!igata_find(vm, "missing", 7));
    wasm_extern_vec_t exports;
    wasm_instance_exports(vm, &exports);
    assert(exports.size == 9);
    wasm_func_t *add = wasm_extern_as_func(exports.data[0]);
    assert(wasm_func_param_arity(add) == 2 && wasm_func_result_arity(add) == 1);
    wasm_val_t a[] = {WASM_I32_VAL(-20), WASM_I32_VAL(62)};
    wasm_val_t out[4];
    wasm_val_vec_t args = {2, a}, results = {1, out}, empty = {0, NULL};
    assert(!wasm_func_call(add, &args, &results));
    assert(out[0].kind == WASM_I32 && out[0].of.i32 == 42);
    expect(wasm_func_call(add, &empty, &results), "InvalidArguments");
    expect(wasm_func_call(add, &args, &empty), "InvalidArguments");
    a[0].kind = WASM_F32;
    expect(wasm_func_call(add, &args, &results), "InvalidArguments");
    a[0] = WASM_I32_VAL(84);
    a[1] = WASM_I32_VAL(0);
    wasm_func_t *div = exports.data[3];
    expect(wasm_func_call(div, &args, &results), "IntegerDivisionByZero");
    assert(out[0].of.i32 == 42);
    a[1] = WASM_I32_VAL(2);
    assert(!wasm_func_call(div, &args, &results) && out[0].of.i32 == 42);
    wasm_func_t *echo = exports.data[2];
    wasm_functype_t *type = wasm_func_type(echo);
    const wasm_valtype_vec_t *p = wasm_functype_params(type);
    const wasm_valtype_vec_t *r = wasm_functype_results(type);
    assert(p->size == 4 && r->size == 4);
    for (int i = 0; i < 4; ++i) {
        assert(wasm_valtype_kind(p->data[i]) == i);
        assert(wasm_valtype_kind(r->data[i]) == 3-i);
    }
    wasm_functype_delete(type);
    wasm_val_t input[] = {WASM_I32_VAL(-1), WASM_I64_VAL(INT64_MIN), WASM_F32_VAL(-0.0f), WASM_F64_VAL(2.5)};
    wasm_val_vec_t multi = {4, input}, values = {4, out};
    assert(!wasm_func_call(echo, &multi, &values));
    assert(out[0].of.f64 == 2.5 && signbit(out[1].of.f32));
    assert(out[2].of.i64 == INT64_MIN && out[3].of.i32 == -1);
    assert(igata_memory_size(vm).value == 65536);
    assert(igata_memory_read(vm, 0, 4).value == 73);
    assert(!igata_memory_write(vm, 65528, 8, UINT64_MAX).error);
    assert(igata_memory_write(vm, 65529, 8, 0).error);
    assert(igata_memory_read(vm, UINT64_MAX, 8).error);
    assert(igata_memory_read(vm, 1, 9).error);
    assert(igata_memory_read(vm, 65528, 8).value == UINT64_MAX);
    wasm_func_t *weird = igata_find(vm, "x\0z\"\\", 5);
    assert(weird && !wasm_func_call(weird, &empty, &results));
    assert(out[0].of.i32 == 777);
    wasm_instance_delete(vm);
    expect(wasm_func_call(weird, &empty, &results), "InvalidReference");
    wasm_func_delete(weird);
    wasm_extern_vec_delete(&exports);
    assert(!igata_instance_new(0, &trap));
    expect(trap, "FuelExhausted");
    return 0;
}
