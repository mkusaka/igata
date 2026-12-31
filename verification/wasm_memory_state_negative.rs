//! Intentionally false data segment and memory.init source claims.
mod wasm_memory_state;
use vstd::prelude::*;
use wasm_memory_state::*;
use wasm_memory_state::wasm_semantics::*;

verus! {

pub open spec fn sample_init(stack: Seq<Value>) -> MemoryFrame {
    MemoryFrame {
        frame: Frame { pc: 0, stack, locals: Seq::empty(), store: Store {
            memories: seq![seq![1u8, 2u8, 3u8], seq![9u8]], globals: Seq::empty(),
        } },
        data: seq![seq![4u8, 5u8], seq![6u8]],
        memory_types: seq![MemoryType { address_type: ValueType::I64, page_size: PageSize::OneByte,
            minimum: 0, maximum: None }, MemoryType { address_type: ValueType::I32, page_size: PageSize::OneByte,
            minimum: 0, maximum: None }],
    }
}

proof fn incorrect_memory64_init_uses_i64_source()
    ensures memory_step(sample_init(seq![Value::I64(0), Value::I64(0), Value::I32(1)]),
        MemoryOp::Init(0, 0), true) != MemoryTransition::Invalid,
{
    let s = sample_init(seq![Value::I64(0), Value::I64(0), Value::I32(1)]);
    assert(valid_memory(s, 0) && valid_data(s, 0));
    lemma_memory_init_i32_source_len(s, 0, 0);
}

proof fn incorrect_memory64_init_uses_i64_length()
    ensures memory_step(sample_init(seq![Value::I64(0), Value::I32(0), Value::I64(1)]),
        MemoryOp::Init(0, 0), true) != MemoryTransition::Invalid,
{
    let s = sample_init(seq![Value::I64(0), Value::I32(0), Value::I64(1)]);
    assert(valid_memory(s, 0) && valid_data(s, 0));
    lemma_memory_init_i32_source_len(s, 0, 0);
}

proof fn incorrect_init_oob_destination_partially_writes()
    ensures memory_step(sample_init(seq![Value::I64(2), Value::I32(0), Value::I32(2)]),
        MemoryOp::Init(0, 0), true) == MemoryTransition::Trap(TrapKind::MemoryOutOfBounds,
            ExtendedStore { core: Store { memories: seq![seq![1u8,2u8,4u8],seq![9u8]], globals: Seq::empty() },
                ..extended_store(sample_init(seq![Value::I64(2), Value::I32(0), Value::I32(2)])) }),
{
    let s = sample_init(seq![Value::I64(2), Value::I32(0), Value::I32(2)]);
    assert(valid_memory(s, 0) && valid_data(s, 0));
    lemma_memory_init_oob(s, 0, 0, 2, 0, 2);
}

proof fn incorrect_zero_length_init_accepts_out_of_range_source()
    ensures memory_step(sample_init(seq![Value::I64(0), Value::I32(3), Value::I32(0)]),
        MemoryOp::Init(0,0), true) != MemoryTransition::Trap(TrapKind::MemoryOutOfBounds,
            extended_store(sample_init(seq![Value::I64(0), Value::I32(3), Value::I32(0)]))),
{
    let s = sample_init(seq![Value::I64(0), Value::I32(3), Value::I32(0)]);
    assert(valid_memory(s, 0) && valid_data(s, 0));
    lemma_memory_init_oob(s, 0, 0, 0, 3, 0);
}

proof fn incorrect_init_clears_segment_after_copy()
    ensures match memory_step(sample_init(seq![Value::I64(0), Value::I32(0), Value::I32(1)]), MemoryOp::Init(0,0), true) {
        MemoryTransition::Next(next) => next.data[0].len() == 0,
        _ => false,
    },
{
    let s = sample_init(seq![Value::I64(0), Value::I32(0), Value::I32(1)]);
    assert(valid_memory(s, 0) && valid_data(s, 0));
    lemma_memory_init_exact(s, 0, 0, 0, 0, 1);
}

proof fn incorrect_drop_erases_other_segments()
    ensures match memory_step(sample_init(Seq::empty()), MemoryOp::DataDrop(0), true) {
        MemoryTransition::Next(next) => next.data[1].len() == 0,
        _ => false,
    },
{
    let s = sample_init(Seq::empty());
    assert(valid_data(s, 0));
    lemma_data_drop_exact(s, 0);
}

proof fn incorrect_drop_then_nonzero_init_succeeds()
    ensures match memory_step(sample_init(seq![Value::I64(0), Value::I32(0), Value::I32(1)]), MemoryOp::DataDrop(0), true) {
        MemoryTransition::Next(dropped) => memory_step(dropped, MemoryOp::Init(0,0), true)
            != MemoryTransition::Trap(TrapKind::MemoryOutOfBounds, extended_store(dropped)),
        _ => false,
    },
{
    let s = sample_init(seq![Value::I64(0), Value::I32(0), Value::I32(1)]);
    assert(valid_memory(s, 0) && valid_data(s, 0));
    lemma_drop_then_init(s, 0, 0, 0, 0, 1);
}

proof fn incorrect_empty_segment_zero_length_at_end_traps()
    ensures match memory_step(sample_init(seq![Value::I64(3), Value::I32(0), Value::I32(0)]), MemoryOp::DataDrop(0), true) {
        MemoryTransition::Next(dropped) => memory_step(dropped, MemoryOp::Init(0,0), true)
            == MemoryTransition::Trap(TrapKind::MemoryOutOfBounds, extended_store(dropped)),
        _ => false,
    },
{
    let s = sample_init(seq![Value::I64(3), Value::I32(0), Value::I32(0)]);
    assert(valid_memory(s, 0) && valid_data(s, 0));
    lemma_drop_then_init(s, 0, 0, 3, 0, 0);
}

}
