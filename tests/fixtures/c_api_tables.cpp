#include "wasm.h"
#include <cassert>

int main() {
    auto *engine = wasm_engine_new();
    auto *store = wasm_store_new(engine);
    wasm_limits_t limits{0, 1};
    auto *type = wasm_tabletype_new(wasm_valtype_new_funcref(), &limits);
    auto *t = wasm_table_new(store, type, nullptr);
    wasm_tabletype_delete(type);
    assert(wasm_table_size(t) == 0 && wasm_table_grow(t, 1, nullptr));
    assert(!wasm_table_grow(t, 1, nullptr) && wasm_table_size(t) == 1);
    wasm_table_delete(t);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
}
