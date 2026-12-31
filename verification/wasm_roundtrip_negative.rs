//! Negative controls for source memory/global roundtrip fixtures.
mod wasm_semantics;
use vstd::prelude::*;
use wasm_semantics::*;

verus! {

proof fn incorrect_oob_store_succeeds()
    ensures wasm_memory_roundtrip(1u32, 7u32, Store {
        memories: seq![seq![0u8, 0u8, 0u8, 0u8]], globals: Seq::empty()
    }) is Return,
{
    let store = Store { memories: seq![seq![0u8, 0u8, 0u8, 0u8]], globals: Seq::empty() };
    assert(store.memories[0].len() == 4);
    lemma_memory_roundtrip_oob(1u32, 7u32, store);
}

proof fn incorrect_roundtrip_returns_old_value()
    ensures wasm_memory_roundtrip(0u32, 7u32, Store {
        memories: seq![seq![0u8, 0u8, 0u8, 0u8]], globals: Seq::empty()
    }) == Transition::Return(seq![Value::I32(0u32)], Store {
        memories: seq![seq![0u8, 0u8, 0u8, 0u8]], globals: Seq::empty()
    }),
{
    let store = Store { memories: seq![seq![0u8, 0u8, 0u8, 0u8]], globals: Seq::empty() };
    assert(store.memories[0].len() == 4);
    lemma_memory_roundtrip_preserves_unrelated_state(0u32, 7u32, store);
}

proof fn incorrect_global_get_returns_old_value()
    ensures wasm_global_roundtrip(7u32, Store {
        memories: Seq::empty(), globals: seq![Global { value: Value::I32(3u32), mutable: true }]
    }) == Transition::Return(seq![Value::I32(3u32)], Store {
        memories: Seq::empty(), globals: seq![Global { value: Value::I32(3u32), mutable: true }]
    }),
{
    let store = Store { memories: Seq::empty(), globals: seq![Global { value: Value::I32(3u32), mutable: true }] };
    assert(store.globals[0].mutable && value_type(store.globals[0].value) == ValueType::I32);
    lemma_global_roundtrip_preserves_unrelated_state(7u32, store);
}

proof fn incorrect_immutable_global_roundtrip_allowed()
    ensures wasm_global_roundtrip(7u32, Store {
        memories: Seq::empty(), globals: seq![Global { value: Value::I32(3u32), mutable: false }]
    }) is Return,
{
    let store = Store { memories: Seq::empty(), globals: seq![Global { value: Value::I32(3u32), mutable: false }] };
    assert(!store.globals[0].mutable);
    lemma_wasm_global_roundtrip(7u32, store);
}

}
