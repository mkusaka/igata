//! Deliberately incorrect lowering controls for the independent store semantics.
mod wasm_semantics;
use vstd::prelude::*;
use wasm_semantics::*;

verus! {

// A big-endian lowering of this little-endian load is false.
proof fn incorrect_big_endian_lowering()
    ensures load_le_i32(seq![0x12u8, 0x34u8, 0x56u8, 0x78u8], 0)
        == Some(0x12345678u32),
{
    let bytes = seq![0x12u8, 0x34u8, 0x56u8, 0x78u8];
    assert(bytes.len() == 4);
    assert(bytes[0] == 0x12u8);
    assert(bytes[1] == 0x34u8);
    assert(bytes[2] == 0x56u8);
    assert(bytes[3] == 0x78u8);
    assert((0x12u32 | (0x34u32 << 8u32) | (0x56u32 << 16u32)
        | (0x78u32 << 24u32)) == 0x78563412u32) by (bit_vector);
    assert(load_le_i32(bytes, 0) == Some(0x78563412u32));
}

// Adding one to the largest i32 address wraps in machine arithmetic,
// but a WebAssembly effective memory address must not wrap.
proof fn incorrect_wrapping_effective_address()
    ensures load_le_i32(seq![0u8, 0u8, 0u8, 0u8], 4294967295 + 1) == Some(0u32),
{
    lemma_memory32_effective_address_no_wrap(seq![0u8, 0u8, 0u8, 0u8]);
}

pub open spec fn immutable_frame() -> Frame {
    Frame {
        pc: 0,
        locals: Seq::empty(),
        stack: seq![Value::I32(42u32)],
        store: Store {
            memories: Seq::empty(),
            globals: seq![Global { value: Value::I32(7u32), mutable: false }],
        },
    }
}

// A lowering cannot write an immutable Wasm global on an invalid input.
proof fn incorrect_immutable_global_write()
    ensures execute_global_set(immutable_frame(), 0) != Transition::Invalid,
{
    lemma_global_set_reject_immutable_or_wrong_type(immutable_frame(), 0);
}

}
