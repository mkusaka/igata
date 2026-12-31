//! Deliberately incorrect width/sign/whole-store source memory properties.
mod wasm_semantics;
use vstd::prelude::*;
use wasm_semantics::*;

verus! {

proof fn incorrect_i32_load8_signed_zero_extends()
    ensures integer_load_value(IntegerLoadKind::I32Load8S, 0x80u64) == Value::I32(0x80u32),
{
    lemma_integer_memory_sign_examples();
}

proof fn incorrect_i64_load32_unsigned_sign_extends()
    ensures integer_load_value(IntegerLoadKind::I64Load32U, 0x8000_0000u64) == Value::I64(0xffff_ffff_8000_0000u64),
{
    lemma_integer_memory_sign_examples();
}

proof fn incorrect_full_i64_load_narrows()
    ensures integer_load_value(IntegerLoadKind::I64Full, 0x1234_5678_9abc_def0u64) == Value::I64(0x9abc_def0u64),
{
    lemma_integer_memory_sign_examples();
}

proof fn incorrect_store8_overwrites_next_byte()
    ensures store_le_width(seq![0u8, 0xabu8], 0, 1, 0x1234u64) == Some(seq![0x34u8, 0x12u8]),
{
    let bytes = seq![0u8, 0xabu8];
    lemma_le_width_roundtrip(bytes, 0, 1, 0x1234u64);
    let written = store_le_width(bytes, 0, 1, 0x1234u64).unwrap();
    assert(written[1] == 0xabu8);
}

proof fn incorrect_effective_address_wraps()
    ensures load_le_width(seq![0u8, 0u8], 4294967295 + 1, 2) == Some(0u64),
{
    lemma_all_width_effective_address_no_wrap(seq![0u8, 0u8], 2, 0u64);
}

proof fn incorrect_oob_roundtrip_changes_store()
    ensures wasm_integer_memory_roundtrip(MemArg { memory: 0, offset: 0, address_type: ValueType::I32 },
        IntegerStoreKind::I64Store16, IntegerLoadKind::I64Load16S, Value::I32(1u32), Value::I64(7u64),
        Store { memories: seq![seq![0u8, 0u8]], globals: seq![Global { value: Value::I32(3u32), mutable: true }] })
        == Transition::Trap(TrapKind::MemoryOutOfBounds,
        Store { memories: seq![seq![0u8, 7u8]], globals: seq![Global { value: Value::I32(3u32), mutable: true }] }),
{
    let store = Store { memories: seq![seq![0u8, 0u8]], globals: seq![Global { value: Value::I32(3u32), mutable: true }] };
    assert(store.memories[0].len() == 2);
    lemma_wasm_integer_memory_roundtrip(
        MemArg { memory: 0, offset: 0, address_type: ValueType::I32 },
        IntegerStoreKind::I64Store16, IntegerLoadKind::I64Load16S, Value::I32(1u32), Value::I64(7u64), store, 1, 7u64);
}

proof fn incorrect_store_accepts_wrong_source_width()
    ensures integer_store_bits(IntegerStoreKind::I32Store8, Value::I64(7u64)) == Some(7u64),
{
}

}
