#include "igata.hpp"
#include <cassert>

int main() {
    auto *engine = wasm_engine_new();
    auto *store = wasm_store_new(engine);
    auto *type = wasm_globaltype_new(wasm_valtype_new_i64(), WASM_VAR);
    auto value = WASM_I64_VAL(-123);
    auto *original = wasm_global_new(store, type, &value);
    auto *alias = wasm_global_copy(original);
    wasm_globaltype_delete(type);
    wasm_global_delete(original);
    wasm_global_get(alias, &value);
    assert(value.kind == WASM_I64 && value.of.i64 == -123);
    wasm_global_delete(alias);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
}
