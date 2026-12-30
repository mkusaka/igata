#include "wasm.h"
#include <assert.h>
#include <stdio.h>

static size_t position(FILE *input, wasm_frame_t *frame, uint32_t index, size_t offset, int opcode) {
    assert(wasm_frame_func_index(frame) == index);
    assert(wasm_frame_func_offset(frame) == offset);
    size_t pos = wasm_frame_module_offset(frame);
    assert(!fseek(input, (long)pos, SEEK_SET) && fgetc(input) == opcode);
    return pos;
}

int main(int argc, char **argv) {
    assert(argc == 2);
    FILE *input = fopen(argv[1], "rb");
    assert(input);
    wasm_instance_t *vm = igata_instance_new(10000, NULL);
    assert(vm);
    wasm_extern_vec_t exports;
    wasm_instance_exports(vm, &exports);
    assert(exports.size == 4);
    wasm_val_t zero = WASM_I32_VAL(0), result;
    wasm_val_vec_t args = {1, &zero}, out = {1, &result}, empty = {0, NULL};
    wasm_trap_t *trap = wasm_func_call(exports.data[1], &empty, &out);
    assert(trap && !wasm_trap_origin(trap));
    wasm_trap_delete(trap);
    trap = wasm_func_call(exports.data[1], &args, &out);
    assert(trap);
    wasm_frame_t *origin = wasm_trap_origin(trap);
    wasm_trap_t *copy = wasm_trap_copy(trap);
    wasm_trap_delete(trap);
    wasm_frame_vec_t trace;
    wasm_trap_trace(copy, &trace);
    wasm_trap_delete(copy);
    assert(trace.size == 3);
    size_t first = position(input, origin, 0, 5, 0x6d);
    assert(position(input, trace.data[0], 0, 5, 0x6d) == first);
    position(input, trace.data[1], 2, 3, 0x10);
    position(input, trace.data[2], 3, 3, 0x10);
    wasm_frame_vec_delete(&trace);
    for (int i = 0; i <= 2; i += 2) {
        trap = wasm_func_call(exports.data[i], &args, &out);
        assert(trap);
        wasm_trap_trace(trap, &trace);
        wasm_trap_delete(trap);
        assert(trace.size == 1);
        assert(position(input, trace.data[0], 1, 5, 0x6d) > first);
        wasm_frame_vec_delete(&trace);
    }
    trap = wasm_func_call(exports.data[3], &empty, &empty);
    assert(trap);
    wasm_trap_trace(trap, &trace);
    wasm_trap_delete(trap);
    assert(trace.size == 2);
    position(input, trace.data[0], 5, 1, 0x08);
    position(input, trace.data[1], 6, 1, 0x10);
    wasm_frame_vec_delete(&trace);
    wasm_extern_vec_delete(&exports);
    wasm_instance_delete(vm);
    assert(wasm_frame_instance(origin) == vm && igata_fuel(vm).value > 0);
    wasm_frame_delete(origin);
    fclose(input);
    return 0;
}
