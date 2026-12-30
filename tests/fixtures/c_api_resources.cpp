#include "igata.hpp"
#include <cassert>

int main() {
    igata::instance a, b;
    wasm_extern_vec_t left, right;
    wasm_instance_exports(a.get(), &left);
    wasm_instance_exports(b.get(), &right);
    auto *table = wasm_extern_as_table(left.data[3]);
    assert(!wasm_table_set(table, 1, wasm_func_as_ref(right.data[5])));
    assert(wasm_table_set(table, 1, wasm_func_as_ref(left.data[5])));
    assert(a.call("dispatch", {igata_i32(1)})[0].of.i32 == 42);
    wasm_val_t value = igata_i32(41);
    wasm_global_set(wasm_extern_as_global(left.data[1]), &value);
    assert(a.call("read")[0].of.i32 == 41 && b.call("read")[0].of.i32 == 9);
    wasm_extern_vec_delete(&left);
    wasm_extern_vec_delete(&right);
}
