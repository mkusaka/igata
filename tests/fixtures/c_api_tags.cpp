#include "wasm.h"
#include <cassert>

int main() {
    auto *engine = wasm_engine_new();
    auto *store = wasm_store_new(engine);
    auto *signature = wasm_functype_new_1_0(wasm_valtype_new_i32());
    auto *type = wasm_tagtype_new(signature);
    auto *tag = igata_tag_new(store, type);
    wasm_tagtype_delete(type);
    auto *bad = igata_throw(tag);
    assert(bad && bad->code == 23);
    wasm_trap_delete(bad);
    wasm_tag_delete(tag);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
}
