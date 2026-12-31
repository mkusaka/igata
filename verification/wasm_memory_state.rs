//! Proof-only extension of the independent typed core source semantics.
//! Data segments, page metadata and nondeterministic growth outcome remain
//! separate from compiler/native runtime allocation and module linking.
#[path = "wasm_semantics.rs"]
pub mod wasm_semantics;
use vstd::prelude::*;
use wasm_semantics::*;

verus! {

pub ghost enum PageSize { OneByte, Standard64Ki }

pub ghost struct MemoryType {
    pub address_type: ValueType,
    pub page_size: PageSize,
    pub minimum: nat,
    pub maximum: Option<nat>,
}

pub ghost struct ExtendedStore {
    pub core: Store,
    pub data: Seq<Seq<u8>>,
    pub memory_types: Seq<MemoryType>,
}

pub ghost struct MemoryFrame {
    pub frame: Frame,
    // Metadata and data segment identities resolved by independent linking.
    // Keeping this projection outside the old core Frame preserves its API.
    pub data: Seq<Seq<u8>>,
    pub memory_types: Seq<MemoryType>,
}

pub ghost enum MemoryOp {
    Init(nat, nat), // resolved destination memory identity, data segment identity
    DataDrop(nat),
    Size(nat),
    Grow(nat),
}

pub ghost enum MemoryTransition {
    Next(MemoryFrame),
    Return(Seq<Value>, ExtendedStore),
    Trap(TrapKind, ExtendedStore),
    Invalid,
}

pub open spec fn extended_store(s: MemoryFrame) -> ExtendedStore {
    ExtendedStore { core: s.frame.store, data: s.data, memory_types: s.memory_types }
}

pub open spec fn bytes_for_pages(page: PageSize, count: nat) -> nat {
    match page { PageSize::OneByte => count, PageSize::Standard64Ki => count * 65536 }
}

pub open spec fn size_in_pages(page: PageSize, bytes: nat) -> nat {
    match page { PageSize::OneByte => bytes, PageSize::Standard64Ki => bytes / 65536 }
}

pub open spec fn whole_pages(page: PageSize, bytes: nat) -> bool {
    match page { PageSize::OneByte => true, PageSize::Standard64Ki => bytes % 65536 == 0 }
}

// Core standard pages have at most 2^(address bits - 16) pages. The
// one-byte-page proposal also requires the page count to fit its address
// result type. The memory64/custom-page combination uses the corresponding
// representable-width generalization as an explicitly scoped model.
pub open spec fn page_count_limit(ty: ValueType, page: PageSize) -> nat {
    match (ty, page) {
        (ValueType::I32, PageSize::OneByte) => 4294967295,
        (ValueType::I32, PageSize::Standard64Ki) => 65536,
        (ValueType::I64, PageSize::OneByte) => 18446744073709551615,
        (ValueType::I64, PageSize::Standard64Ki) => 281474976710656,
    }
}

pub open spec fn declared_cap(ty: MemoryType) -> nat {
    match ty.maximum {
        Some(cap) => cap,
        None => page_count_limit(ty.address_type, ty.page_size),
    }
}

pub open spec fn memory_type_valid(ty: MemoryType) -> bool {
    ty.minimum <= declared_cap(ty)
        && declared_cap(ty) <= page_count_limit(ty.address_type, ty.page_size)
}

pub open spec fn valid_memory(s: MemoryFrame, memory: nat) -> bool {
    s.frame.store.memories.len() == s.memory_types.len()
        && memory < s.memory_types.len()
        && memory_type_valid(s.memory_types[memory as int])
        && whole_pages(s.memory_types[memory as int].page_size, s.frame.store.memories[memory as int].len())
        && s.memory_types[memory as int].minimum <= size_in_pages(s.memory_types[memory as int].page_size,
            s.frame.store.memories[memory as int].len())
        && size_in_pages(s.memory_types[memory as int].page_size, s.frame.store.memories[memory as int].len())
            <= declared_cap(s.memory_types[memory as int])
}

pub open spec fn mem_page_count(s: MemoryFrame, memory: nat) -> nat {
    size_in_pages(s.memory_types[memory as int].page_size, s.frame.store.memories[memory as int].len())
}

pub open spec fn valid_data(s: MemoryFrame, data: nat) -> bool {
    data < s.data.len() && s.data[data as int].len() <= 4294967295
}

pub open spec fn page_count_value(ty: ValueType, pages: nat) -> Value {
    match ty { ValueType::I32 => Value::I32(pages as u32), ValueType::I64 => Value::I64(pages as u64) }
}

pub open spec fn grow_failure_value(ty: ValueType) -> Value {
    match ty { ValueType::I32 => Value::I32(u32::MAX), ValueType::I64 => Value::I64(u64::MAX) }
}

pub open spec fn grow_bytes(old: Seq<u8>, page: PageSize, delta: nat) -> Seq<u8> {
    Seq::new(old.len() + bytes_for_pages(page, delta), |i: int| {
        if i < old.len() { old[i] } else { 0u8 }
    })
}

pub open spec fn update_memory(s: MemoryFrame, memory: nat, bytes: Seq<u8>, stack: Seq<Value>) -> MemoryFrame {
    MemoryFrame { frame: Frame { pc: s.frame.pc + 1, stack,
        store: Store { memories: s.frame.store.memories.update(memory as int, bytes), ..s.frame.store },
        ..s.frame }, ..s }
}

pub open spec fn advance_memory_frame(s: MemoryFrame, stack: Seq<Value>) -> MemoryFrame {
    MemoryFrame { frame: Frame { pc: s.frame.pc + 1, stack, ..s.frame }, ..s }
}

// Pure source semantics for the extra memory operation family. Growth is
// intentionally nondeterministic via the explicit allocation decision:
// declared/architectural bounds force failure, while even a feasible growth
// can fail due to embedder resources. No host allocation is modeled here.
#[verifier::opaque]
pub open spec fn memory_step(s: MemoryFrame, op: MemoryOp, allocation_succeeds: bool) -> MemoryTransition {
    let h = s.frame.stack.len();
    match op {
        MemoryOp::DataDrop(data) => if valid_data(s, data) {
            MemoryTransition::Next(MemoryFrame {
                frame: Frame { pc: s.frame.pc + 1, ..s.frame },
                data: s.data.update(data as int, Seq::empty()), ..s })
        } else { MemoryTransition::Invalid },
        MemoryOp::Init(memory, data) => if h < 3 || !valid_memory(s, memory) || !valid_data(s, data) {
            MemoryTransition::Invalid
        } else {
            let ty = s.memory_types[memory as int].address_type;
            let dest = s.frame.stack[(h - 3) as int];
            let source = s.frame.stack[(h - 2) as int];
            let len = s.frame.stack[(h - 1) as int];
            // Even memory64 uses i32 segment index/length operands in memory.init.
            match (address_value(dest, ty), source, len) {
                (Some(d), Value::I32(i), Value::I32(n)) =>
                    match copy_bytes(s.frame.store.memories[memory as int], s.data[data as int], d, i as nat, n as nat) {
                        Some(written) => MemoryTransition::Next(update_memory(s, memory, written,
                            s.frame.stack.subrange(0, (h - 3) as int))),
                        None => MemoryTransition::Trap(TrapKind::MemoryOutOfBounds, extended_store(s)),
                    },
                _ => MemoryTransition::Invalid,
            }
        },
        MemoryOp::Size(memory) => if valid_memory(s, memory) {
            let ty = s.memory_types[memory as int].address_type;
            MemoryTransition::Next(advance_memory_frame(s,
                s.frame.stack.push(page_count_value(ty, mem_page_count(s, memory)))))
        } else { MemoryTransition::Invalid },
        MemoryOp::Grow(memory) => if h == 0 || !valid_memory(s, memory) {
            MemoryTransition::Invalid
        } else {
            let decl = s.memory_types[memory as int];
            match address_value(s.frame.stack.last(), decl.address_type) {
                Some(delta) => {
                    let old = mem_page_count(s, memory);
                    let prefix = s.frame.stack.subrange(0, (h - 1) as int);
                    if allocation_succeeds && old + delta <= declared_cap(decl) {
                        let grown = grow_bytes(s.frame.store.memories[memory as int], decl.page_size, delta);
                        MemoryTransition::Next(update_memory(s, memory, grown,
                            prefix.push(page_count_value(decl.address_type, old))))
                    } else {
                        MemoryTransition::Next(advance_memory_frame(s,
                            prefix.push(grow_failure_value(decl.address_type))))
                    }
                },
                None => MemoryTransition::Invalid,
            }
        },
    }
}

pub open spec fn memory_step_relation(s: MemoryFrame, op: MemoryOp, t: MemoryTransition) -> bool {
    memory_step(s, op, true) == t || memory_step(s, op, false) == t
}

// Existing typed core source steps embed without changing the extended
// data/metadata state. This adapter is not arbitrary Wasm validation or an
// actual compiler interpretation; callers choose a prevalidated instruction.
pub open spec fn lift_core_step(f: Function, s: MemoryFrame) -> MemoryTransition {
    match wasm_step(f, s.frame) {
        Transition::Next(next) => MemoryTransition::Next(MemoryFrame { frame: next, ..s }),
        Transition::Return(values, store) => MemoryTransition::Return(values,
            ExtendedStore { core: store, data: s.data, memory_types: s.memory_types }),
        Transition::Trap(trap, store) => MemoryTransition::Trap(trap,
            ExtendedStore { core: store, data: s.data, memory_types: s.memory_types }),
        Transition::Invalid => MemoryTransition::Invalid,
    }
}

pub proof fn lemma_page_arithmetic(page: PageSize, bytes: nat, delta: nat)
    requires whole_pages(page, bytes),
    ensures
        bytes_for_pages(page, size_in_pages(page, bytes)) == bytes,
        whole_pages(page, bytes + bytes_for_pages(page, delta)),
        size_in_pages(page, bytes + bytes_for_pages(page, delta)) == size_in_pages(page, bytes) + delta,
{
    match page {
        PageSize::OneByte => {},
        PageSize::Standard64Ki => {
            assert(bytes % 65536 == 0);
            assert(bytes == bytes / 65536 * 65536);
            assert(bytes + delta * 65536 == (bytes / 65536 + delta) * 65536);
        },
    }
}

pub proof fn lemma_page_limit_representable(ty: ValueType, page: PageSize, pages: nat)
    requires pages <= page_count_limit(ty, page),
    ensures address_value(page_count_value(ty, pages), ty) == Some(pages),
        match ty {
            ValueType::I32 => bytes_for_pages(page, pages) <= 4294967296,
            ValueType::I64 => bytes_for_pages(page, pages) <= 18446744073709551616,
        },
{
}

pub proof fn lemma_memory_size_exact(s: MemoryFrame, memory: nat)
    requires valid_memory(s, memory),
    ensures memory_step(s, MemoryOp::Size(memory), true) == MemoryTransition::Next(advance_memory_frame(s,
        s.frame.stack.push(page_count_value(s.memory_types[memory as int].address_type, mem_page_count(s, memory))))),
        memory_step(s, MemoryOp::Size(memory), false) == memory_step(s, MemoryOp::Size(memory), true),
        address_value(page_count_value(s.memory_types[memory as int].address_type, mem_page_count(s, memory)),
            s.memory_types[memory as int].address_type) == Some(mem_page_count(s, memory)),
{
    reveal(memory_step);
    let ty = s.memory_types[memory as int];
    lemma_page_limit_representable(ty.address_type, ty.page_size, mem_page_count(s, memory));
}

pub proof fn lemma_grow_bytes_exact(old: Seq<u8>, page: PageSize, delta: nat)
    requires whole_pages(page, old.len()),
    ensures
        grow_bytes(old, page, delta).len() == old.len() + bytes_for_pages(page, delta),
        whole_pages(page, grow_bytes(old, page, delta).len()),
        size_in_pages(page, grow_bytes(old, page, delta).len()) == size_in_pages(page, old.len()) + delta,
        forall |i: int| 0 <= i < old.len() ==> #[trigger] grow_bytes(old, page, delta)[i] == old[i],
        forall |i: int| old.len() <= i < grow_bytes(old, page, delta).len()
            ==> #[trigger] grow_bytes(old, page, delta)[i] == 0u8,
        delta == 0 ==> grow_bytes(old, page, delta) == old,
{
    lemma_page_arithmetic(page, old.len(), delta);
    if delta == 0 { assert(grow_bytes(old, page, delta) =~= old); }
}

pub proof fn lemma_memory_grow_success(s: MemoryFrame, memory: nat, delta: nat)
    requires valid_memory(s, memory), s.frame.stack.len() > 0,
        address_value(s.frame.stack.last(), s.memory_types[memory as int].address_type) == Some(delta),
        mem_page_count(s, memory) + delta <= declared_cap(s.memory_types[memory as int]),
    ensures match memory_step(s, MemoryOp::Grow(memory), true) {
        MemoryTransition::Next(next) => next.frame.pc == s.frame.pc + 1 && next.frame.locals == s.frame.locals
            && next.frame.stack == s.frame.stack.subrange(0, (s.frame.stack.len() - 1) as int).push(
                page_count_value(s.memory_types[memory as int].address_type, mem_page_count(s, memory)))
            && valid_memory(next, memory) && mem_page_count(next, memory) == mem_page_count(s, memory) + delta
            && next.data == s.data && next.memory_types == s.memory_types && next.frame.store.globals == s.frame.store.globals
            && next.frame.store.memories.len() == s.frame.store.memories.len()
            && next.frame.store.memories[memory as int].len() == s.frame.store.memories[memory as int].len()
                + bytes_for_pages(s.memory_types[memory as int].page_size, delta)
            && (forall |i: int| 0 <= i < s.frame.store.memories.len() && i != memory
                ==> #[trigger] next.frame.store.memories[i] == s.frame.store.memories[i])
            && (forall |i: int| 0 <= i < s.frame.store.memories[memory as int].len()
                ==> #[trigger] next.frame.store.memories[memory as int][i] == s.frame.store.memories[memory as int][i])
            && (forall |i: int| s.frame.store.memories[memory as int].len() <= i < next.frame.store.memories[memory as int].len()
                ==> #[trigger] next.frame.store.memories[memory as int][i] == 0u8)
            && (delta == 0 ==> extended_store(next) == extended_store(s)),
        _ => false,
    },
{
    reveal(memory_step);
    let old = s.frame.store.memories[memory as int];
    let decl = s.memory_types[memory as int];
    lemma_grow_bytes_exact(old, decl.page_size, delta);
    let grown = grow_bytes(old, decl.page_size, delta);
    let memories = s.frame.store.memories.update(memory as int, grown);
    assert(memories[memory as int] == grown);
    assert forall |i: int| 0 <= i < s.frame.store.memories.len() && i != memory
        implies #[trigger] memories[i] == s.frame.store.memories[i] by {}
    if delta == 0 { assert(memories =~= s.frame.store.memories); }
}

pub proof fn lemma_memory_grow_failure(s: MemoryFrame, memory: nat, delta: nat, allocation_succeeds: bool)
    requires valid_memory(s, memory), s.frame.stack.len() > 0,
        address_value(s.frame.stack.last(), s.memory_types[memory as int].address_type) == Some(delta),
        !allocation_succeeds || mem_page_count(s, memory) + delta > declared_cap(s.memory_types[memory as int]),
    ensures memory_step(s, MemoryOp::Grow(memory), allocation_succeeds) == MemoryTransition::Next(advance_memory_frame(s,
        s.frame.stack.subrange(0, (s.frame.stack.len() - 1) as int).push(
            grow_failure_value(s.memory_types[memory as int].address_type)))),
{
    reveal(memory_step);
}

pub proof fn lemma_memory_grow_nondeterministic(s: MemoryFrame, memory: nat, delta: nat)
    requires valid_memory(s, memory), s.frame.stack.len() > 0,
        address_value(s.frame.stack.last(), s.memory_types[memory as int].address_type) == Some(delta),
        mem_page_count(s, memory) + delta <= declared_cap(s.memory_types[memory as int]),
    ensures
        memory_step_relation(s, MemoryOp::Grow(memory), memory_step(s, MemoryOp::Grow(memory), true)),
        memory_step_relation(s, MemoryOp::Grow(memory), MemoryTransition::Next(advance_memory_frame(s,
            s.frame.stack.subrange(0, (s.frame.stack.len() - 1) as int).push(
                grow_failure_value(s.memory_types[memory as int].address_type))))),
{
    lemma_memory_grow_failure(s, memory, delta, false);
}

pub proof fn lemma_memory_grow_wrong_delta_type(s: MemoryFrame, memory: nat)
    requires valid_memory(s, memory), s.frame.stack.len() > 0,
        value_type(s.frame.stack.last()) != s.memory_types[memory as int].address_type,
    ensures memory_step(s, MemoryOp::Grow(memory), true) == MemoryTransition::Invalid,
{
    reveal(memory_step);
}

pub proof fn lemma_memory_init_exact(s: MemoryFrame, memory: nat, data: nat, dst: nat, src: u32, len: u32)
    requires valid_memory(s, memory), valid_data(s, data), s.frame.stack.len() >= 3,
        address_value(s.frame.stack[(s.frame.stack.len() - 3) as int], s.memory_types[memory as int].address_type) == Some(dst),
        s.frame.stack[(s.frame.stack.len() - 2) as int] == Value::I32(src),
        s.frame.stack[(s.frame.stack.len() - 1) as int] == Value::I32(len),
        dst + len as nat <= s.frame.store.memories[memory as int].len(),
        src as nat + len as nat <= s.data[data as int].len(),
    ensures match memory_step(s, MemoryOp::Init(memory, data), true) {
        MemoryTransition::Next(next) => next.frame.pc == s.frame.pc + 1 && next.frame.locals == s.frame.locals
            && next.frame.stack == s.frame.stack.subrange(0, (s.frame.stack.len() - 3) as int)
            && next.data == s.data && next.memory_types == s.memory_types && next.frame.store.globals == s.frame.store.globals
            && next.frame.store.memories.len() == s.frame.store.memories.len()
            && next.frame.store.memories[memory as int].len() == s.frame.store.memories[memory as int].len()
            && (forall |i: int| 0 <= i < s.frame.store.memories.len() && i != memory
                ==> #[trigger] next.frame.store.memories[i] == s.frame.store.memories[i])
            && (forall |i: int| dst <= i < dst + len as nat
                ==> #[trigger] next.frame.store.memories[memory as int][i] == s.data[data as int][src as int + i - dst as int])
            && (forall |i: int| 0 <= i < s.frame.store.memories[memory as int].len()
                && (i < dst || i >= dst + len as nat)
                ==> #[trigger] next.frame.store.memories[memory as int][i] == s.frame.store.memories[memory as int][i]),
        _ => false,
    },
{
    reveal(memory_step);
    let written = copy_bytes(s.frame.store.memories[memory as int], s.data[data as int], dst, src as nat, len as nat).unwrap();
    let memories = s.frame.store.memories.update(memory as int, written);
    assert(memories[memory as int] == written);
    assert forall |i: int| 0 <= i < s.frame.store.memories.len() && i != memory
        implies #[trigger] memories[i] == s.frame.store.memories[i] by {}
}

pub proof fn lemma_memory_init_oob(s: MemoryFrame, memory: nat, data: nat, dst: nat, src: u32, len: u32)
    requires valid_memory(s, memory), valid_data(s, data), s.frame.stack.len() >= 3,
        address_value(s.frame.stack[(s.frame.stack.len() - 3) as int], s.memory_types[memory as int].address_type) == Some(dst),
        s.frame.stack[(s.frame.stack.len() - 2) as int] == Value::I32(src),
        s.frame.stack[(s.frame.stack.len() - 1) as int] == Value::I32(len),
        dst + len as nat > s.frame.store.memories[memory as int].len() || src as nat + len as nat > s.data[data as int].len(),
    ensures memory_step(s, MemoryOp::Init(memory, data), true) == MemoryTransition::Trap(TrapKind::MemoryOutOfBounds, extended_store(s)),
{
    reveal(memory_step);
}

pub proof fn lemma_memory_init_i32_source_len(s: MemoryFrame, memory: nat, data: nat)
    requires valid_memory(s, memory), valid_data(s, data), s.frame.stack.len() >= 3,
        value_type(s.frame.stack[(s.frame.stack.len() - 2) as int]) != ValueType::I32
            || value_type(s.frame.stack[(s.frame.stack.len() - 1) as int]) != ValueType::I32,
    ensures memory_step(s, MemoryOp::Init(memory, data), true) == MemoryTransition::Invalid,
{
    reveal(memory_step);
}

pub proof fn lemma_data_drop_exact(s: MemoryFrame, data: nat)
    requires valid_data(s, data),
    ensures match memory_step(s, MemoryOp::DataDrop(data), true) {
        MemoryTransition::Next(next) => next.frame == (Frame { pc: s.frame.pc + 1, ..s.frame })
            && next.memory_types == s.memory_types && next.data.len() == s.data.len()
            && next.data[data as int] == Seq::<u8>::empty()
            && (forall |i: int| 0 <= i < s.data.len() && i != data ==> #[trigger] next.data[i] == s.data[i])
            && valid_data(next, data),
        _ => false,
    },
{
    reveal(memory_step);
    let dropped = s.data.update(data as int, Seq::empty());
    assert forall |i: int| 0 <= i < s.data.len() && i != data implies #[trigger] dropped[i] == s.data[i] by {}
}

pub proof fn lemma_data_drop_idempotent(s: MemoryFrame, data: nat)
    requires valid_data(s, data),
    ensures match memory_step(s, MemoryOp::DataDrop(data), true) {
        MemoryTransition::Next(next) => memory_step(next, MemoryOp::DataDrop(data), true)
            == MemoryTransition::Next(advance_memory_frame(next, next.frame.stack)),
        _ => false,
    },
{
    reveal(memory_step);
    let dropped = s.data.update(data as int, Seq::<u8>::empty());
    assert(dropped.update(data as int, Seq::empty()) =~= dropped);
}

pub proof fn lemma_dropped_segment_init(s: MemoryFrame, memory: nat, data: nat, dst: nat, src: u32, len: u32)
    requires valid_memory(s, memory), valid_data(s, data), s.data[data as int].len() == 0,
        s.frame.stack.len() >= 3,
        address_value(s.frame.stack[(s.frame.stack.len() - 3) as int], s.memory_types[memory as int].address_type) == Some(dst),
        s.frame.stack[(s.frame.stack.len() - 2) as int] == Value::I32(src),
        s.frame.stack[(s.frame.stack.len() - 1) as int] == Value::I32(len),
    ensures if src == 0 && len == 0 && dst <= s.frame.store.memories[memory as int].len() {
        memory_step(s, MemoryOp::Init(memory, data), true) == MemoryTransition::Next(advance_memory_frame(s,
            s.frame.stack.subrange(0, (s.frame.stack.len() - 3) as int)))
    } else {
        memory_step(s, MemoryOp::Init(memory, data), true) == MemoryTransition::Trap(TrapKind::MemoryOutOfBounds, extended_store(s))
    },
{
    reveal(memory_step);
    if src == 0 && len == 0 && dst <= s.frame.store.memories[memory as int].len() {
        let old = s.frame.store.memories[memory as int];
        lemma_bulk_zero_length(old, s.data[data as int], dst, 0, 0);
        assert(s.frame.store.memories.update(memory as int, old) =~= s.frame.store.memories);
    }
}

pub proof fn lemma_grow_then_size(s: MemoryFrame, memory: nat, delta: nat)
    requires valid_memory(s, memory), s.frame.stack.len() > 0,
        address_value(s.frame.stack.last(), s.memory_types[memory as int].address_type) == Some(delta),
        mem_page_count(s, memory) + delta <= declared_cap(s.memory_types[memory as int]),
    ensures match memory_step(s, MemoryOp::Grow(memory), true) {
        MemoryTransition::Next(next) => match memory_step(next, MemoryOp::Size(memory), true) {
            MemoryTransition::Next(final_state) => final_state.frame.pc == s.frame.pc + 2
                && extended_store(final_state) == extended_store(next)
                && final_state.frame.stack == s.frame.stack.subrange(0, (s.frame.stack.len() - 1) as int)
                    .push(page_count_value(s.memory_types[memory as int].address_type, mem_page_count(s, memory)))
                    .push(page_count_value(s.memory_types[memory as int].address_type, mem_page_count(s, memory) + delta)),
            _ => false,
        },
        _ => false,
    },
{
    lemma_memory_grow_success(s, memory, delta);
    if let MemoryTransition::Next(next) = memory_step(s, MemoryOp::Grow(memory), true) {
        lemma_memory_size_exact(next, memory);
    }
}

pub proof fn lemma_growth_cap_forces_failure(s: MemoryFrame, memory: nat, delta: nat)
    requires valid_memory(s, memory), s.frame.stack.len() > 0,
        address_value(s.frame.stack.last(), s.memory_types[memory as int].address_type) == Some(delta),
        mem_page_count(s, memory) + delta > declared_cap(s.memory_types[memory as int]),
    ensures memory_step(s, MemoryOp::Grow(memory), true) == memory_step(s, MemoryOp::Grow(memory), false),
        forall |t: MemoryTransition| #[trigger] memory_step_relation(s, MemoryOp::Grow(memory), t)
            ==> t == MemoryTransition::Next(advance_memory_frame(s,
                s.frame.stack.subrange(0, (s.frame.stack.len() - 1) as int).push(
                    grow_failure_value(s.memory_types[memory as int].address_type)))),
{
    lemma_memory_grow_failure(s, memory, delta, true);
    lemma_memory_grow_failure(s, memory, delta, false);
}

pub proof fn lemma_drop_then_init(s: MemoryFrame, memory: nat, data: nat, dst: nat, src: u32, len: u32)
    requires valid_memory(s, memory), valid_data(s, data), s.frame.stack.len() >= 3,
        address_value(s.frame.stack[(s.frame.stack.len() - 3) as int], s.memory_types[memory as int].address_type) == Some(dst),
        s.frame.stack[(s.frame.stack.len() - 2) as int] == Value::I32(src),
        s.frame.stack[(s.frame.stack.len() - 1) as int] == Value::I32(len),
    ensures match memory_step(s, MemoryOp::DataDrop(data), true) {
        MemoryTransition::Next(dropped) => if src == 0 && len == 0 && dst <= s.frame.store.memories[memory as int].len() {
            memory_step(dropped, MemoryOp::Init(memory, data), true) == MemoryTransition::Next(advance_memory_frame(dropped,
                dropped.frame.stack.subrange(0, (dropped.frame.stack.len() - 3) as int)))
        } else {
            memory_step(dropped, MemoryOp::Init(memory, data), true) == MemoryTransition::Trap(
                TrapKind::MemoryOutOfBounds, extended_store(dropped))
        },
        _ => false,
    },
{
    lemma_data_drop_exact(s, data);
    if let MemoryTransition::Next(dropped) = memory_step(s, MemoryOp::DataDrop(data), true) {
        assert(valid_memory(dropped, memory));
        lemma_dropped_segment_init(dropped, memory, data, dst, src, len);
    }
}

pub proof fn lemma_lift_core_preserves_extra(f: Function, s: MemoryFrame)
    ensures match lift_core_step(f, s) {
        MemoryTransition::Next(next) => next.data == s.data && next.memory_types == s.memory_types,
        MemoryTransition::Return(_, store) | MemoryTransition::Trap(_, store) =>
            store.data == s.data && store.memory_types == s.memory_types,
        MemoryTransition::Invalid => true,
    },
{
}

}
