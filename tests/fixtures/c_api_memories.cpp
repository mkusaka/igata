#include "wasm.h"
#include <cassert>

int main() {
    auto *engine = wasm_engine_new();
    auto *store = wasm_store_new(engine);
    wasm_limits_t limits{0, 1};
    auto *type = wasm_memorytype_new(&limits);
    auto *mem = wasm_memory_new(store, type);
    assert(mem && wasm_memory_size(mem) == 0 && wasm_memory_data(mem) == nullptr);
    wasm_memorytype_delete(type);
    assert(wasm_memory_grow(mem, 1) && !wasm_memory_grow(mem, 1));
    auto *alias = wasm_memory_copy(mem);
    wasm_memory_data(mem)[65535] = 23;
    wasm_memory_delete(mem);
    assert(wasm_memory_data(alias)[65535] == 23);
    wasm_memory_delete(alias);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
}
