#include "igata.hpp"
#include <cassert>

static wasm_trap_t *echo(void *, const wasm_val_vec_t *args, wasm_val_vec_t *results) {
    wasm_val_copy(results->data, args->data);
    return nullptr;
}

int main() {
    igata::instance first(igata_limits_default(), {{echo, nullptr}});
    igata::instance second(igata_limits_default(), {{echo, nullptr}});
    auto values = first.call("get");
    wasm_extern_vec_t exports;
    wasm_instance_exports(second.get(), &exports);
    assert(igata_global_set(exports.data[0], values.data()) == 2);
    assert(!wasm_table_set(exports.data[1], 0, values[0].of.ref));
    wasm_val_t args[] = {values[0], WASM_INIT_VAL};
    wasm_val_vec_t input = WASM_ARRAY_VEC(args);
    wasm_val_vec_t output;
    wasm_val_vec_new_uninitialized(&output, 2);
    auto *trap = wasm_func_call(exports.data[3], &input, &output);
    assert(trap && trap->code == 2);
    wasm_trap_delete(trap);
    wasm_val_vec_delete(&output);
    wasm_val_delete(values.data());
    wasm_extern_vec_delete(&exports);
}
