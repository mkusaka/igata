//! Intentionally false page-count and growth source claims.
mod wasm_memory_state;
use vstd::prelude::*;
use wasm_memory_state::*;
use wasm_memory_state::wasm_semantics::*;

verus! {

pub open spec fn growth_frame(ty: ValueType, page: PageSize, bytes: Seq<u8>, cap: Option<nat>, stack: Seq<Value>) -> MemoryFrame {
    MemoryFrame {
        frame: Frame { pc: 3, locals: Seq::empty(), stack, store: Store { memories: seq![bytes,seq![9u8]], globals: Seq::empty() } },
        data: seq![seq![1u8]],
        memory_types: seq![MemoryType { address_type: ty, page_size: page, minimum: 0, maximum: cap },
            MemoryType { address_type: ValueType::I32, page_size: PageSize::OneByte, minimum: 0, maximum: None }],
    }
}

pub open spec fn sample_growth() -> MemoryFrame {
    growth_frame(ValueType::I32, PageSize::OneByte, seq![7u8,8u8], Some(5), seq![Value::I32(2)])
}

proof fn incorrect_standard_size_counts_bytes()
    ensures match memory_step(growth_frame(ValueType::I32, PageSize::Standard64Ki,
        Seq::new(131072, |i: int| 0u8), None, Seq::empty()), MemoryOp::Size(0), true) {
        MemoryTransition::Next(next) => next.frame.stack.last() == Value::I32(131072),
        _ => false,
    },
{
    let s = growth_frame(ValueType::I32, PageSize::Standard64Ki, Seq::new(131072, |i: int| 0u8), None, Seq::empty());
    assert(valid_memory(s, 0));
    lemma_memory_size_exact(s, 0);
}

proof fn incorrect_custom_size_assumes_64ki_pages()
    ensures match memory_step(sample_growth(), MemoryOp::Size(0), true) {
        MemoryTransition::Next(next) => next.frame.stack.last() == Value::I32(0),
        _ => false,
    },
{
    let s = sample_growth();
    assert(valid_memory(s, 0));
    lemma_memory_size_exact(s, 0);
}

proof fn incorrect_successful_grow_returns_new_size()
    ensures match memory_step(sample_growth(), MemoryOp::Grow(0), true) {
        MemoryTransition::Next(next) => next.frame.stack.last() == Value::I32(4),
        _ => false,
    },
{
    let s = sample_growth();
    assert(valid_memory(s, 0));
    lemma_memory_grow_success(s, 0, 2);
}

proof fn incorrect_grow_initializes_new_bytes_nonzero()
    ensures match memory_step(sample_growth(), MemoryOp::Grow(0), true) {
        MemoryTransition::Next(next) => next.frame.store.memories[0][2] == 255u8,
        _ => false,
    },
{
    let s = sample_growth();
    assert(valid_memory(s, 0));
    lemma_memory_grow_success(s, 0, 2);
}

proof fn incorrect_resource_failure_still_grows()
    ensures match memory_step(sample_growth(), MemoryOp::Grow(0), false) {
        MemoryTransition::Next(next) => next.frame.store.memories[0].len() == 4,
        _ => false,
    },
{
    let s = sample_growth();
    assert(valid_memory(s, 0));
    lemma_memory_grow_failure(s, 0, 2, false);
}

proof fn incorrect_declared_maximum_is_ignored()
    ensures match memory_step(MemoryFrame { frame: Frame { stack: seq![Value::I32(4)], ..sample_growth().frame }, ..sample_growth() },
        MemoryOp::Grow(0), true) {
        MemoryTransition::Next(next) => next.frame.store.memories[0].len() == 6,
        _ => false,
    },
{
    let s = MemoryFrame { frame: Frame { stack: seq![Value::I32(4)], ..sample_growth().frame }, ..sample_growth() };
    assert(valid_memory(s, 0));
    lemma_memory_grow_failure(s, 0, 4, true);
}

proof fn incorrect_page_count_wrap_allows_overflow_growth()
    ensures match memory_step(growth_frame(ValueType::I32, PageSize::OneByte, seq![7u8,8u8], None,
        seq![Value::I32(u32::MAX)]), MemoryOp::Grow(0), true) {
        MemoryTransition::Next(next) => next.frame.stack.last() == Value::I32(2),
        _ => false,
    },
{
    let s = growth_frame(ValueType::I32, PageSize::OneByte, seq![7u8,8u8], None, seq![Value::I32(u32::MAX)]);
    assert(valid_memory(s, 0));
    lemma_memory_grow_failure(s, 0, u32::MAX as nat, true);
}

proof fn incorrect_memory64_growth_failure_uses_i32_sentinel()
    ensures match memory_step(growth_frame(ValueType::I64, PageSize::OneByte, seq![7u8,8u8], None,
        seq![Value::I64(u64::MAX)]), MemoryOp::Grow(0), true) {
        MemoryTransition::Next(next) => next.frame.stack.last() == Value::I32(u32::MAX),
        _ => false,
    },
{
    let s = growth_frame(ValueType::I64, PageSize::OneByte, seq![7u8,8u8], None, seq![Value::I64(u64::MAX)]);
    assert(valid_memory(s, 0));
    lemma_memory_grow_failure(s, 0, u64::MAX as nat, true);
}

proof fn incorrect_growth_destroys_unrelated_memory()
    ensures match memory_step(sample_growth(), MemoryOp::Grow(0), true) {
        MemoryTransition::Next(next) => next.frame.store.memories[1][0] == 0u8,
        _ => false,
    },
{
    let s = sample_growth();
    assert(valid_memory(s, 0));
    lemma_memory_grow_success(s, 0, 2);
}

}
