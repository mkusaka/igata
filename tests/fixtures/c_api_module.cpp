#include "c_api_surface.h"
#include <cassert>

static wasm_trap_t *noop(const wasm_val_vec_t *, wasm_val_vec_t *) { return nullptr; }

int main() {
    check_c_api();
    auto *engine = wasm_engine_new();
    auto *store = wasm_store_new(engine);
    auto *module = igata_module_new(store);
    auto *bad = wasm_functype_new_0_0();
    auto *f = wasm_func_new(store, bad, noop);
    wasm_functype_delete(bad);
    wasm_extern_t *bindings[] = {f, f};
    wasm_extern_vec_t imports = WASM_ARRAY_VEC(bindings);
    wasm_trap_t *trap = nullptr;
    assert(!wasm_instance_new(store, module, &imports, &trap));
    assert(trap && trap->code == 21);
    wasm_trap_delete(trap);
    wasm_func_delete(f);
    wasm_module_delete(module);
    wasm_store_delete(store);
    wasm_engine_delete(engine);
}
