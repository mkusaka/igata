#include "igata.hpp"
#include <cassert>

static wasm_trap_t *bias(void *ctx, const wasm_val_vec_t *args, wasm_val_vec_t *results) {
    results->data[0] = igata_i32(args->data[0].of.i32 + *static_cast<int *>(ctx));
    return nullptr;
}
static wasm_trap_t *fail(void *, const wasm_val_vec_t *, wasm_val_vec_t *) {
    return igata_trap(4);
}

int main() {
    int a = 3, b = 9;
    igata::instance vm(igata_limits_default(), {{bias, &a}, {bias, &b}, {fail, nullptr}});
    assert(vm.call("run")[0].of.i32 == 42);
    try {
        vm.call("vector", {igata_i32(0), igata_v128(0, 0)});
        assert(false);
    } catch (const std::runtime_error &e) {
        assert(std::string_view(e.what()) == "Unreachable");
    }
}
