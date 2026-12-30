#include <wasm.h>
#include <cassert>

int main() {
    auto *engine = wasm_engine_new();
    auto *store = wasm_store_new(engine);
    auto *obj = wasm_foreign_new(store);
    auto *copy = wasm_foreign_copy(obj);
    assert(wasm_foreign_same(obj, copy));
    wasm_foreign_delete(obj);
    int item = 1;
    wasm_foreign_set_host_info(copy, &item);
    const auto *ref = wasm_foreign_as_ref_const(copy);
    assert(wasm_foreign_get_host_info(wasm_ref_as_foreign_const(ref)) == &item);
    wasm_foreign_delete(copy);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
}
