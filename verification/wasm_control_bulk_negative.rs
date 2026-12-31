//! Deliberately incorrect control and bulk source operations.
mod wasm_semantics;
use vstd::prelude::*;
use wasm_semantics::*;

verus! {

pub open spec fn empty_store() -> Store { Store { memories: Seq::empty(), globals: Seq::empty() } }

proof fn incorrect_local_tee_pops_value()
    ensures wasm_step(Function { code: seq![Instr::ExtraControl(ExtraControlOp::LocalTee(0))],
        local_types: seq![ValueType::I32], results: Seq::empty() },
        Frame { pc: 0, locals: seq![Value::I32(1u32)], stack: seq![Value::I32(9u32)], store: empty_store() })
        == Transition::Next(Frame { pc: 1, locals: seq![Value::I32(9u32)], stack: Seq::empty(), store: empty_store() }),
{
    let f = Function { code: seq![Instr::ExtraControl(ExtraControlOp::LocalTee(0))],
        local_types: seq![ValueType::I32], results: Seq::empty() };
    let frame = Frame { pc: 0, locals: seq![Value::I32(1u32)], stack: seq![Value::I32(9u32)], store: empty_store() };
    assert(frame.stack.last() == Value::I32(9u32));
    lemma_local_tee_transition(f, frame, 0);
}

proof fn incorrect_return_rejects_operand_prefix()
    ensures wasm_step(Function { code: seq![Instr::ExtraControl(ExtraControlOp::Return)],
        local_types: Seq::empty(), results: seq![ValueType::I32] },
        Frame { pc: 0, locals: Seq::empty(), stack: seq![Value::I64(99u64),Value::I32(7u32)], store: empty_store() })
        == Transition::Invalid,
{
    let f = Function { code: seq![Instr::ExtraControl(ExtraControlOp::Return)],
        local_types: Seq::empty(), results: seq![ValueType::I32] };
    let frame = Frame { pc: 0, locals: Seq::empty(), stack: seq![Value::I64(99u64),Value::I32(7u32)], store: empty_store() };
    assert(frame.stack.subrange(1, 2) =~= seq![Value::I32(7u32)]);
    assert(typed_values(frame.stack.subrange(1, 2), f.results));
    lemma_explicit_return_transition(f, frame);
}

proof fn incorrect_unreachable_is_nop()
    ensures wasm_step(Function { code: seq![Instr::ExtraControl(ExtraControlOp::Unreachable)],
        local_types: Seq::empty(), results: Seq::empty() },
        Frame { pc: 0, locals: Seq::empty(), stack: Seq::empty(), store: empty_store() })
        == Transition::Next(Frame { pc: 1, locals: Seq::empty(), stack: Seq::empty(), store: empty_store() }),
{
    let f = Function { code: seq![Instr::ExtraControl(ExtraControlOp::Unreachable)], local_types: Seq::empty(), results: Seq::empty() };
    let frame = Frame { pc: 0, locals: Seq::empty(), stack: Seq::empty(), store: empty_store() };
    lemma_unreachable_transition(f, frame);
}

proof fn incorrect_br_table_signed_high_bit_takes_first()
    ensures selected_branch_label(0x8000_0000u32,
        seq![Label { target: 1, base: 0, types: Seq::empty() }],
        Label { target: 2, base: 0, types: Seq::empty() })
        == (Label { target: 1, base: 0, types: Seq::empty() }),
{
    lemma_br_table_default_unsigned(seq![Label { target: 1, base: 0, types: Seq::empty() }],
        Label { target: 2, base: 0, types: Seq::empty() });
}

proof fn incorrect_copy_overlap_smears_bytes()
    ensures copy_bytes(seq![1u8, 2u8, 3u8, 4u8], seq![1u8, 2u8, 3u8, 4u8], 1, 0, 3)
        == Some(seq![1u8, 1u8, 1u8, 1u8]),
{
    lemma_bulk_copy_overlap_examples();
}

proof fn incorrect_zero_length_oob_fill_succeeds()
    ensures fill_bytes(seq![0u8], 2, 0, 7u8) == Some(seq![0u8]),
{
    lemma_bulk_zero_length(seq![0u8], seq![0u8], 2, 0, 7u8);
}

proof fn incorrect_mixed_copy_uses_wider_length_type()
    ensures bulk_copy_length_type(BulkTarget { memory: 0, address_type: ValueType::I32 },
        BulkTarget { memory: 1, address_type: ValueType::I64 }) == ValueType::I64,
{
    lemma_bulk_copy_mixed_length(BulkTarget { memory: 0, address_type: ValueType::I32 },
        BulkTarget { memory: 1, address_type: ValueType::I64 });
}

pub open spec fn copy_frame() -> Frame {
    Frame { pc: 0, locals: Seq::empty(), stack: seq![Value::I32(0u32), Value::I32(0u32), Value::I32(3u32)],
        store: Store { memories: seq![seq![0u8, 0u8], seq![1u8, 2u8, 3u8]], globals: Seq::empty() } }
}

proof fn incorrect_oob_copy_partially_writes()
    ensures execute_bulk_memory(copy_frame(), BulkMemoryOp::Copy(
        BulkTarget { memory: 0, address_type: ValueType::I32 },
        BulkTarget { memory: 1, address_type: ValueType::I32 }))
        == Transition::Trap(TrapKind::MemoryOutOfBounds,
            Store { memories: seq![seq![1u8, 2u8], seq![1u8, 2u8, 3u8]], globals: Seq::empty() }),
{
    let f = copy_frame();
    let dst = BulkTarget { memory: 0, address_type: ValueType::I32 };
    let src = BulkTarget { memory: 1, address_type: ValueType::I32 };
    assert(f.store.memories[0].len() == 2 && f.store.memories[1].len() == 3);
    assert(f.stack[0] == Value::I32(0u32) && f.stack[1] == Value::I32(0u32) && f.stack[2] == Value::I32(3u32));
    lemma_bulk_copy_oob(f, dst, src, 0, 0, 3);
}

pub open spec fn fill_frame() -> Frame {
    Frame { pc: 0, locals: Seq::empty(),
        stack: seq![Value::I32(1u32), Value::I32(0x1234u32), Value::I32(1u32)],
        store: Store { memories: seq![seq![1u8, 2u8, 3u8]], globals: Seq::empty() } }
}

proof fn incorrect_fill_uses_high_byte()
    ensures match execute_bulk_memory(fill_frame(), BulkMemoryOp::Fill(
        BulkTarget { memory: 0, address_type: ValueType::I32 })) {
        Transition::Next(next) => next.store.memories[0][1] == 0x12u8,
        _ => false,
    },
{
    let f = fill_frame();
    assert(f.store.memories[0].len()==3);
    assert(f.stack[0]==Value::I32(1u32) && f.stack[1]==Value::I32(0x1234u32) && f.stack[2]==Value::I32(1u32));
    lemma_bulk_fill_exact(f, BulkTarget { memory: 0, address_type: ValueType::I32 }, 1, 0x1234u32, 1);
}

proof fn incorrect_bulk_address_wrap_succeeds()
    ensures fill_bytes(seq![0u8, 0u8], 4294967295, 2, 7u8) == Some(seq![7u8, 7u8]),
{
    lemma_bulk_effective_address_no_wrap(seq![0u8, 0u8], 7u8);
}

}
