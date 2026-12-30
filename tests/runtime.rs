#![forbid(unsafe_code)]
#[path = "../src/gc.rs"]
pub mod gc;
include!("../src/runtime.rs");

fn instance() -> Runtime {
    Runtime::new(Limits::default(), 1, 2, 4, 8).unwrap()
}

#[test]
fn no_ambient_imports() {
    assert_eq!(
        ().call("env", "anything", &[], &mut []),
        Err(Trap::UnknownImport)
    );
}

#[test]
fn quotas_apply_before_allocation_and_on_growth() {
    let limits = Limits {
        max_pages: 1,
        max_table: 4,
        ..Limits::default()
    };
    for (pages, entries) in [(2, 0), (0, 5)] {
        assert_eq!(
            Runtime::new(limits.clone(), pages, u32::MAX, entries, u32::MAX).unwrap_err(),
            Trap::ResourceLimitExceeded
        );
    }
    let mut rt = Runtime::new(limits, 0, u32::MAX, 0, u32::MAX).unwrap();
    assert_eq!(rt.grow(1), 0);
    assert_eq!(rt.grow(0), 1);
    assert_eq!(rt.grow(1), GROW_FAILED);
    assert_eq!(rt.grow(u64::MAX), GROW_FAILED);
    assert_eq!(rt.table_grow(7, 4), 0);
    assert_eq!(rt.table_grow(9, 1), GROW_FAILED);
    assert_eq!(rt.table_grow(9, u64::MAX), GROW_FAILED);
    assert_eq!(rt.table, [7; 4]);
    assert_eq!(rt.size(), 1);
}

#[test]
fn snapshot_isolates_mutation_and_shares_cancellation() {
    let mut rt = instance();
    rt.globals.push(0);
    let snapshot = rt.clone();
    rt.table_set(0, 4).unwrap();
    rt.globals[0] = 1;
    rt.memory[0] = 7;
    assert_eq!(snapshot.table_get(0), Ok(u64::MAX));
    assert_eq!(snapshot.globals, [0]);
    assert_eq!(snapshot.memory[0], 0);
    snapshot
        .limits
        .cancel
        .store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(rt.tick(0), Err(Trap::Cancelled));
}

#[test]
fn budgets_trap_at_the_boundary() {
    let mut rt = instance();
    rt.limits.fuel = 7;
    assert_eq!(rt.tick(7), Ok(()));
    assert_eq!(rt.tick(1), Err(Trap::FuelExhausted));
    assert_eq!(rt.limits.fuel, 0);
    rt.limits.max_call_depth = 1;
    assert_eq!(rt.enter(), Ok(()));
    assert_eq!(rt.enter(), Err(Trap::StackOverflow));
    rt.leave();
    assert_eq!(rt.enter(), Ok(()));
    rt.limits.deadline = Some(std::time::Instant::now());
    assert_eq!(rt.tick(0), Err(Trap::DeadlineExceeded));
}

#[test]
fn unaligned_little_endian_round_trip() {
    let mut rt = instance();
    let bits = 0x8042_1357_9abc_def0_u64;
    for (op, load, width) in [
        (0x36, 0x28, 4),
        (0x37, 0x29, 8),
        (0x38, 0x2a, 4),
        (0x39, 0x2b, 8),
        (0x3a, 0x2d, 1),
        (0x3b, 0x2f, 2),
        (0x3c, 0x31, 1),
        (0x3d, 0x33, 2),
        (0x3e, 0x35, 4),
    ] {
        rt.memory[..16].fill(0);
        rt.store(op, 1, 2, bits).unwrap();
        assert_eq!(&rt.memory[3..3 + width], &bits.to_le_bytes()[..width]);
        assert_eq!(rt.memory[3 + width], 0);
        assert_eq!(
            rt.load(load, 2, 1),
            Ok(bits & (u64::MAX >> ((8 - width) * 8)))
        );
        let last = PAGE_SIZE as u64 - width as u64;
        assert_eq!(rt.store(op, last, 0, bits), Ok(()));
        assert_eq!(rt.store(op, last, 1, 0), Err(Trap::MemoryOutOfBounds));
        assert_eq!(rt.load(load, last, 1), Err(Trap::MemoryOutOfBounds));
        assert_eq!(
            &rt.memory[PAGE_SIZE - width..],
            &bits.to_le_bytes()[..width]
        );
    }
}

#[test]
fn loads_extend_to_destination_width() {
    let mut rt = instance();
    rt.memory[..4].fill(0xff);
    for op in [0x2c, 0x2e] {
        assert_eq!(rt.load(op, 0, 0), Ok(u32::MAX as u64));
    }
    for op in [0x30, 0x32, 0x34] {
        assert_eq!(rt.load(op, 0, 0), Ok(u64::MAX));
    }
    assert_eq!(rt.load(0x29, u64::MAX, 2), Err(Trap::MemoryOutOfBounds));
    assert_eq!(rt.store(0x36, 1, u64::MAX, 0), Err(Trap::MemoryOutOfBounds));
}

#[test]
fn copy_overlaps_and_dropped_segments() {
    let mut rt = instance();
    rt.data.push(b"abcdef");
    rt.memory_init(0, 0, 1, 5).unwrap();
    rt.memory_copy(1, 0, 4).unwrap();
    assert_eq!(&rt.memory[..5], b"bbcde");
    rt.memory_copy(0, 1, 4).unwrap();
    assert_eq!(&rt.memory[..5], b"bcdee");
    rt.data[0] = &[];
    assert_eq!(rt.memory_init(0, 65536, 0, 0), Ok(()));
    assert_eq!(rt.memory_init(0, 0, 0, 1), Err(Trap::MemoryOutOfBounds));
    assert_eq!(rt.memory_copy(65537, 0, 0), Err(Trap::MemoryOutOfBounds));
    assert_eq!(rt.memory_fill(1, 0, u64::MAX), Err(Trap::MemoryOutOfBounds));
    assert_eq!(&rt.memory[..5], b"bcdee");
}

#[test]
fn table_bulk_ops_are_atomic_on_error() {
    let mut rt = instance();
    rt.elements.push(std::borrow::Cow::Borrowed(&[1, 2, 3]));
    rt.table_init(0, 1, 0, 3).unwrap();
    rt.table_copy(0, 1, 3).unwrap();
    rt.table_fill(0, 6, 2).unwrap();
    rt.elements[0] = std::borrow::Cow::Borrowed(&[]);
    assert_eq!(rt.table_init(0, 4, 0, 0), Ok(()));
    assert_eq!(rt.table_init(0, 0, 1, 0), Err(Trap::TableOutOfBounds));
    assert_eq!(rt.table_copy(2, 0, 3), Err(Trap::TableOutOfBounds));
    assert_eq!(rt.table_get(4), Err(Trap::TableOutOfBounds));
    assert_eq!(rt.table_set(u64::MAX, 0), Err(Trap::TableOutOfBounds));
    assert_eq!(rt.table, [6, 6, 3, 3]);
}
#[test]
fn division_overflow_remainder_and_subword_operations() {
    for (op, min, negative_one) in [
        (0x6d, 1_u64 << 31, u32::MAX as u64),
        (0x7f, 1_u64 << 63, u64::MAX),
    ] {
        assert_eq!(binary(op, min, negative_one), Err(Trap::IntegerOverflow));
        assert_eq!(binary(op + 2, min, negative_one), Ok(0));
        for offset in 0..4 {
            assert_eq!(
                binary(op + offset, min, 0),
                Err(Trap::IntegerDivisionByZero)
            );
        }
    }
    assert_eq!(binary(0x6a, u32::MAX.into(), 1), Ok(0));
    assert_eq!(binary(0x7c, u64::MAX, 1), Ok(0));
    assert_eq!(binary(0x74, 1, 33), Ok(2));
    assert_eq!(binary(0x86, 1, 65), Ok(2));
    assert_eq!(unary(0xc0, 128), Ok(0xffff_ff80));
    assert_eq!(unary(0xc3, 0x8000), Ok(0xffff_ffff_ffff_8000));
}

#[test]
fn floating_point_min_max_and_nearest() {
    let negative_zero = (-0.0_f64).to_bits();
    for (a, b) in [(0, negative_zero), (negative_zero, 0)] {
        assert_eq!(binary(0xa4, a, b), Ok(negative_zero));
        assert_eq!(binary(0xa5, a, b), Ok(0));
        assert_eq!(binary(0x96, a >> 32, b >> 32), Ok(negative_zero >> 32));
        assert_eq!(binary(0x97, a >> 32, b >> 32), Ok(0));
    }
    for op in [0xa4, 0xa5] {
        assert!(f64::from_bits(binary(op, 1, f64::NAN.to_bits()).unwrap()).is_nan());
    }
    for (input, expected) in [(2.5_f64, 2_f64), (3.5, 4.0), (-0.5, -0.0), (-1.5, -2.0)] {
        assert_eq!(unary(0x9e, input.to_bits()), Ok(expected.to_bits()));
        assert_eq!(
            unary(0x90, (input as f32).to_bits().into()),
            Ok((expected as f32).to_bits().into())
        );
    }
}

#[test]
fn truncating_conversions_check_integral_part_and_nan() {
    assert_eq!(unary(0xaa, (-2147483648.9_f64).to_bits()), Ok(0x8000_0000));
    assert_eq!(
        unary(0xaa, 2147483648_f64.to_bits()),
        Err(Trap::IntegerOverflow)
    );
    assert_eq!(unary(0xab, (-0.99_f64).to_bits()), Ok(0));
    assert_eq!(unary(0xb0, (-(2_f64).powi(63)).to_bits()), Ok(1 << 63));
    assert_eq!(
        unary(0xb1, 2_f64.powi(64).to_bits()),
        Err(Trap::IntegerOverflow)
    );
    for op in [0xa8, 0xa9, 0xaa, 0xab, 0xae, 0xaf, 0xb0, 0xb1] {
        assert_eq!(unary(op, u64::MAX), Err(Trap::InvalidConversionToInteger));
    }
    for op in 0xc5..=0xcc {
        assert_eq!(unary(op, u64::MAX), Ok(0));
    }
    assert_eq!(unary(0xcc, f64::INFINITY.to_bits()), Ok(u64::MAX));
}

#[test]
fn all_scalar_opcodes_accept_well_typed_inputs() {
    for op in 0x45..=0xcc {
        let result = match op {
            0x45 | 0x50 | 0x67..=0x69 | 0x79..=0x7b | 0x8b..=0x91 | 0x99..=0x9f | 0xa7..=0xcc => {
                unary(op, 1)
            }
            _ => binary(op, 1, 1),
        };
        assert!(result.is_ok(), "opcode {op:#x}: {result:?}");
    }
}

#[test]
fn rounding_quiets_signaling_nan_without_changing_bitwise_ops() {
    let single = 0xffa0_0000;
    let double = 0xfff4_0000_0000_0000;
    for op in 0x8d..=0x91 {
        assert_eq!(unary(op, single), Ok(0xffe0_0000));
    }
    for op in 0x9b..=0x9f {
        assert_eq!(unary(op, double), Ok(0xfffc_0000_0000_0000));
    }
    assert_eq!(unary(0x8b, single), Ok(0x7fa0_0000));
    assert_eq!(unary(0x9a, double), Ok(0x7ff4_0000_0000_0000));
}

#[test]
fn memory64_distinguishes_address_width_from_resource_quota() {
    let limits = Limits {
        max_pages: 2,
        ..Limits::default()
    };
    let mut rt = Runtime::new64(limits.clone(), 1, 1 << 48, 0, 1).unwrap();
    assert_eq!(rt.grow(1), 1);
    assert_eq!(rt.grow(1), u64::MAX);
    assert_eq!(rt.grow(u64::MAX), u64::MAX);
    assert_eq!(rt.grow(0), 2);
    assert_eq!(rt.store(0x36, 1 << 32, 0, 0), Err(Trap::MemoryOutOfBounds));
    assert_eq!(rt.load(0x28, 0, 1 << 32), Err(Trap::MemoryOutOfBounds));
    assert_eq!(rt.memory_copy(1 << 32, 0, 0), Err(Trap::MemoryOutOfBounds));
    assert_eq!(rt.table_grow(1, 2), GROW_FAILED);
    assert_eq!(
        Runtime::new64(limits, 1 << 32, 1 << 48, 0, 0).unwrap_err(),
        Trap::ResourceLimitExceeded
    );
}

#[test]
fn multi_memory_shares_quota_and_checks_both_sides_before_copy() {
    let limits = Limits {
        max_pages: 4,
        ..Limits::default()
    };
    let mut rt = Runtime::new(limits.clone(), 1, 4, 0, 0).unwrap();
    rt.extra
        .push(Runtime::new64(limits.clone(), 1, 4, 0, 0).unwrap());
    rt.extra.push(Runtime::new(limits, 1, 4, 0, 0).unwrap());
    assert_eq!(rt.grow_at(1, 1), 1);
    assert_eq!(rt.total_pages(), 4);
    assert_eq!(rt.grow_at(1, 1), u64::MAX);
    assert_eq!(rt.grow_at(0, 1), GROW_FAILED);
    assert_eq!(rt.grow_at(2, 1), GROW_FAILED);
    rt.data.push(b"hello");
    rt.init_at(1, 0, 65536, 0, 5).unwrap();
    rt.copy_between(2, 1, 0, 65536, 5).unwrap();
    rt.copy_between(2, 2, 1, 0, 5).unwrap();
    rt.copy_between(0, 2, 1, 1, 5).unwrap();
    rt.copy_between(1, 0, 0, 1, 5).unwrap();
    for i in 0..3 {
        let offset = usize::from(i != 1);
        assert_eq!(&rt.memory_at(i).unwrap()[offset..offset + 5], b"hello");
    }
    for (di, si, dst, src) in [
        (0, 1, 0, 131070),
        (0, 1, 65533, 0),
        (0, 3, 1, 0),
        (3, 0, 1, 0),
    ] {
        assert_eq!(
            rt.copy_between(di, si, dst, src, 5),
            Err(Trap::MemoryOutOfBounds)
        );
    }
    assert_eq!(&rt.memory[..6], b"\0hello");
    assert_eq!(&rt.memory[65533..], &[0; 3]);
}

#[test]
fn multiple_tables_share_the_quota_but_keep_individual_maxima() {
    let limits = Limits {
        max_table: 10,
        ..Limits::default()
    };
    let mut rt = Runtime::new(limits, 2, 4, 3, 4).unwrap();
    rt.add_table(2, 2).unwrap();
    rt.add_table(3, 5).unwrap();
    assert_eq!(rt.total_table_entries(), 8);
    assert_eq!(rt.add_table(3, 3), Err(Trap::ResourceLimitExceeded));
    assert_eq!(rt.table_grow_at(1, 0, 1), GROW_FAILED);
    assert_eq!(rt.table_grow_at(2, 5, 2), 3);
    assert_eq!(rt.table_grow(0, 1), GROW_FAILED);
    assert_eq!(rt.table_grow_at(2, 8, u64::MAX), GROW_FAILED);
    assert_eq!(rt.table_size_at(2), 5);
    assert_eq!(rt.table_get_at(2, 4), Ok(5));
    assert_eq!(rt.table_get_at(3, 0), Err(Trap::TableOutOfBounds));
    assert_eq!(rt.table_set_at(2, 5, 4), Err(Trap::TableOutOfBounds));
    assert_eq!(rt.total_table_entries(), 10);
}

#[test]
fn cross_table_copy_is_checked_and_overlapping_copy_is_stable() {
    let mut rt = instance();
    rt.add_table(4, 4).unwrap();
    rt.add_table(4, 4).unwrap();
    rt.elements.push(std::borrow::Cow::Borrowed(&[1, 2, 3, 4]));
    rt.table_init_at(1, 0, 0, 0, 4).unwrap();
    rt.table_copy_between(2, 1, 0, 0, 4).unwrap();
    rt.table_copy_between(2, 2, 1, 0, 3).unwrap();
    rt.table_copy_between(0, 2, 0, 0, 4).unwrap();
    rt.table_fill_at(0, 1, 9, 2).unwrap();
    rt.table_copy_between(1, 0, 0, 0, 4).unwrap();
    assert_eq!(rt.table_at(1), Ok(&[1, 9, 9, 3][..]));
    assert_eq!(rt.table_at(2), Ok(&[1, 1, 2, 3][..]));
    for (dt, st, dst, src) in [(0, 2, 1, 0), (1, 2, 0, 1), (3, 0, 0, 0), (0, 3, 0, 0)] {
        assert_eq!(
            rt.table_copy_between(dt, st, dst, src, 4),
            Err(Trap::TableOutOfBounds)
        );
    }
    assert_eq!(rt.table_at(0), Ok(&[1, 9, 9, 3][..]));
    assert_eq!(rt.table_at(1), Ok(&[1, 9, 9, 3][..]));
}

#[test]
fn passive_elements_keep_heap_references_alive_until_drop() {
    let mut rt = instance();
    let object = rt.heap.array_fixed(9, &[42]).unwrap();
    rt.elements.push(std::borrow::Cow::Owned(vec![object]));
    assert_eq!(rt.collect(&[]), Ok(0));
    rt.table_init_at(0, 0, 1, 0, 1).unwrap();
    rt.elements[0] = std::borrow::Cow::Borrowed(&[]);
    assert_eq!(rt.collect(&[]), Ok(0));
    assert_eq!(rt.heap.array_get(rt.table_get(1).unwrap(), 0), Ok(42));
    rt.table_set(1, u64::MAX).unwrap();
    assert_eq!(rt.collect(&[]), Ok(1));
}

#[test]
fn byte_access_checks_empty_memory_and_exact_end_once() {
    let mut rt = instance();
    rt.memory = vec![0; 2];
    for op in [0x3a, 0x3c] {
        rt.store(op, 0, 1, 0x1_80).unwrap();
        assert_eq!(rt.memory, [0, 0x80]);
        for (load, value) in [
            (0x2c, 0xffff_ff80),
            (0x2d, 128),
            (0x30, u64::MAX - 127),
            (0x31, 128),
        ] {
            assert_eq!(rt.load(load, 1, 0), Ok(value));
            assert_eq!(rt.load(load, 1, 1), Err(Trap::MemoryOutOfBounds));
            assert_eq!(rt.load(load, u64::MAX, 1), Err(Trap::MemoryOutOfBounds));
        }
        assert_eq!(rt.store(op, 1, 1, 0), Err(Trap::MemoryOutOfBounds));
        assert_eq!(rt.store(op, u64::MAX, 1, 0), Err(Trap::MemoryOutOfBounds));
        assert_eq!(rt.memory, [0, 0x80]);
    }
    rt.memory.clear();
    assert_eq!(rt.load(0x2d, 0, 0), Err(Trap::MemoryOutOfBounds));
    assert_eq!(rt.store(0x3a, 0, 0, 0), Err(Trap::MemoryOutOfBounds));
}

#[test]
fn same_memory_copy_validates_index_and_both_intervals_before_writing() {
    let mut rt = instance();
    rt.extra.push(instance());
    for i in [0, 1] {
        rt.copy_between(i, i, 65536, 65536, 0).unwrap();
        for (dst, src, len) in [
            (0, 65536, 1),
            (65536, 0, 1),
            (65537, 0, 0),
            (0, u64::MAX, 1),
        ] {
            assert_eq!(
                rt.copy_between(i, i, dst, src, len),
                Err(Trap::MemoryOutOfBounds)
            );
        }
    }
    for i in [2, usize::MAX] {
        assert_eq!(rt.copy_between(i, i, 0, 0, 0), Err(Trap::MemoryOutOfBounds));
    }
}

#[test]
fn uninterrupted_fill_requires_exclusive_uncancelled_owner() {
    use std::sync::{Arc, atomic::Ordering};
    let mut rt = instance();
    assert!(rt.can_batch_without_poll());
    let token = Arc::clone(&rt.limits.cancel);
    let weak = Arc::downgrade(&token);
    assert!(!rt.can_batch_without_poll());
    drop(token);
    assert!(!rt.can_batch_without_poll());
    drop(weak);
    assert!(rt.can_batch_without_poll());

    rt.set_request_cancel(Some(Default::default()));
    assert!(!rt.can_batch_without_poll());
    rt.set_request_cancel(None);
    rt.limits.deadline = Some(std::time::Instant::now() + std::time::Duration::from_secs(1));
    assert!(!rt.can_batch_without_poll());
    rt.limits.deadline = None;

    // A request may arrive between the entry checkpoint and the prefix check.
    let token = Arc::clone(&rt.limits.cancel);
    rt.tick(12).unwrap();
    token.store(true, Ordering::Relaxed);
    drop(token);
    assert!(!rt.can_batch_without_poll());
    assert_eq!(rt.tick(12), Err(Trap::Cancelled));
}
