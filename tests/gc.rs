use igata::{
    Trap,
    gc::{Heap, i31, i31_get, is_i31, pack, unpack},
};

#[test]
fn i31_is_unboxed_and_wraps_to_31_bits() {
    assert_eq!(i31(1), i31(0x8000_0001));
    assert!(is_i31(i31(0)));
    assert!(!is_i31(u64::MAX));
    assert_eq!(i31_get(i31(0x4000_0000), true), Ok(0xc000_0000));
    assert_eq!(i31_get(i31(u64::MAX), true), Ok(0xffff_ffff));
    assert_eq!(i31_get(i31(u64::MAX), false), Ok(0x7fff_ffff));
    assert_eq!(i31_get(u64::MAX, false), Err(Trap::NullReference));
    assert_eq!(i31_get(0, true), Err(Trap::InvalidReference));
}

#[test]
fn packed_fields_truncate_before_sign_extension() {
    assert_eq!(pack(u128::MAX, 8), 255);
    assert_eq!(pack(u128::MAX, 16), 65535);
    assert_eq!(pack(u128::MAX, 0), u128::MAX);
    assert_eq!(unpack(0x1ff, 8, false), 255);
    assert_eq!(unpack(0x180, 8, true), 0xffff_ff80);
    assert_eq!(unpack(0x18000, 16, true), 0xffff_8000);
}

#[test]
fn storage_rejects_null_wrong_kind_and_out_of_range_handles() {
    let mut h = Heap::new(10);
    let r = h.struct_new(7, &[3, u128::MAX]).unwrap();
    let a = h.array_fixed(4, &[0, 1, 2]).unwrap();
    assert_eq!(h.type_id(r), Ok(7));
    assert!(h.is_struct(r) && !h.is_array(r));
    assert!(h.is_array(a) && !h.is_struct(a));
    assert_eq!(h.struct_get(r, 1), Ok(u128::MAX));
    assert_eq!(h.struct_get(r, 2), Err(Trap::InvalidReference));
    assert_eq!(h.array_len(r), Err(Trap::InvalidReference));
    assert_eq!(h.struct_get(a, 0), Err(Trap::InvalidReference));
    assert_eq!(h.array_get(a, 3), Err(Trap::ArrayOutOfBounds));
    assert_eq!(h.array_set(a, u64::MAX, 3), Err(Trap::ArrayOutOfBounds));
    assert_eq!(h.struct_get(u64::MAX, 0), Err(Trap::NullReference));
    assert_eq!(h.type_id(i31(7)), Err(Trap::InvalidReference));
    assert_eq!(h.type_id(r ^ 32), Err(Trap::InvalidReference));
}

#[test]
fn quota_counts_empty_objects_and_prevents_huge_allocations() {
    let mut h = Heap::new(3);
    assert_eq!(
        h.array_new(1, 0, u64::MAX),
        Err(Trap::ResourceLimitExceeded)
    );
    assert_eq!(h.array_new(1, 0, 3), Err(Trap::ResourceLimitExceeded));
    let r = h.array_new(1, 9, 2).unwrap();
    assert_eq!(h.array_get(r, 1), Ok(9));
    assert_eq!(h.struct_new(2, &[]), Err(Trap::ResourceLimitExceeded));
    assert_eq!(h.set_limit(2), Err(Trap::ResourceLimitExceeded));
    assert_eq!(h.used_values(), 3);
    assert_eq!(h.collect(&[]), Ok(1));
    assert_eq!(h.set_limit(1), Ok(()));
    h.struct_new(2, &[]).unwrap();
    assert_eq!(h.used_values(), 1);
    assert_eq!(h.array_new(3, 0, 0), Err(Trap::ResourceLimitExceeded));
}

#[test]
fn overlap_and_out_of_bounds_copy() {
    let mut h = Heap::new(10);
    let a = h.array_fixed(1, &[2, 3, 4, 5]).unwrap();
    let b = h.array_new(1, 8, 4).unwrap();
    h.array_copy(a, 1, a, 0, 3).unwrap();
    h.array_copy(b, 0, a, 0, 4).unwrap();
    h.array_fill(a, 0, 7, 4).unwrap();
    assert_eq!(h.array_copy(b, 1, a, 0, 4), Err(Trap::ArrayOutOfBounds));
    assert_eq!(h.array_copy(b, 0, a, 1, 4), Err(Trap::ArrayOutOfBounds));
    assert_eq!(h.array_fill(b, 1, 0, u64::MAX), Err(Trap::ArrayOutOfBounds));
    h.array_fill(b, 4, 0, 0).unwrap();
    for (i, v) in [2, 2, 3, 4].into_iter().enumerate() {
        assert_eq!(h.array_get(b, i as u64), Ok(v));
    }
}

#[test]
fn cycles_and_stale_handles_survive_slot_reuse_safely() {
    let mut h = Heap::new(4);
    let a = h.struct_new(1, &[0]).unwrap();
    let b = h.array_fixed(2, &[a as u128]).unwrap();
    h.struct_set(a, 0, b as u128).unwrap();
    let snapshot = h.clone();
    assert_eq!(h.collect(&[a, a, 0, u64::MAX]), Ok(0));
    assert_eq!(h.collect(&[]), Ok(2));
    assert_eq!(h.used_values(), 0);
    let c = h.array_new(3, 1, 3).unwrap();
    assert_ne!(b, c);
    assert_eq!(h.array_get(b, 0), Err(Trap::InvalidReference));
    assert_eq!(h.collect(&[a, b]), Ok(1));
    assert_eq!(snapshot.array_get(b, 0), Ok(a as u128));
}

#[test]
fn deep_marking_does_not_recurse_on_the_native_stack() {
    let mut h = Heap::new(100_000);
    let mut head = u64::MAX;
    for _ in 0..50_000 {
        head = h.struct_new(1, &[head as u128]).unwrap();
    }
    assert_eq!(h.collect(&[head]), Ok(0));
    assert_eq!(h.collect(&[]), Ok(50_000));
}

#[test]
fn generated_guest_preserves_packed_fields_arrays_and_i31() {
    use std::{fs, path::Path, process::Command};
    let dir = std::env::temp_dir().join(format!("igata-objects-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    igata::generate(
        Path::new("tests/guests/objects.wat"),
        &dir,
        &igata::Options {
            split_crates: 2,
            ..Default::default()
        },
    )
    .unwrap();
    fs::write(dir.join("src/main.rs"), include_str!("fixtures/objects.in")).unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .env("CARGO_PROFILE_DEV_PANIC", "abort")
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn array_subslice_preserves_bits_and_identity_without_aliasing() {
    let mut h = Heap::new(8);
    let a = h.array_fixed(3, &[42, u128::MAX, 17]).unwrap();
    let b = h.array_new_array(4, a, 1, 2).unwrap();
    assert_ne!(a, b);
    assert_eq!(h.type_id(b), Ok(4));
    h.array_set(a, 1, 0).unwrap();
    assert_eq!(h.array_get(b, 0), Ok(u128::MAX));
    assert_eq!(h.array_get(b, 1), Ok(17));
    let empty = h.array_new_array(4, a, 3, 0).unwrap();
    assert_eq!(h.array_len(empty), Ok(0));
    assert_eq!(
        h.array_new_array(4, a, 3, 0),
        Err(Trap::ResourceLimitExceeded)
    );
    for (start, len) in [(4, 0), (3, 1), (2, u64::MAX), (u64::MAX, 2)] {
        assert_eq!(
            h.array_new_array(4, a, start, len),
            Err(Trap::ArrayOutOfBounds)
        );
    }
    assert_eq!(
        h.array_new_array(4, u64::MAX, 0, 0),
        Err(Trap::NullReference)
    );
    assert_eq!(h.used_values(), 8);
}

#[test]
fn memory_array_snapshots_across_widths_and_shared_memories() {
    use igata::{Limits, Runtime};
    for shared in [false, true] {
        let mut rt = Runtime::new(Limits::default(), 1, 2, 0, 0).unwrap();
        rt.extra
            .push(Runtime::new64(Limits::default(), 1, 2, 0, 0).unwrap());
        if shared {
            rt.share_memories(&[0, 1]).unwrap();
        }
        for idx in 0..=1 {
            let mut writer = rt.clone();
            let target = if shared { &mut writer } else { &mut rt };
            let mem = if idx == 0 {
                target
            } else {
                &mut target.extra[0]
            };
            let bytes: [u8; 32] = std::array::from_fn(|i| (i + 1 + idx * 64) as u8);
            mem.with_memory_mut(|buf| buf[1..33].copy_from_slice(&bytes));
            for width in [1, 2, 4, 8, 16] {
                let r = rt.array_new_memory(7, idx, 1, 2, width).unwrap();
                for j in 0..2 {
                    let mut elem = [0; 16];
                    elem[..width].copy_from_slice(&bytes[j * width..(j + 1) * width]);
                    assert_eq!(
                        rt.heap.array_get(r, j as u64),
                        Ok(u128::from_le_bytes(elem))
                    );
                }
                let end = 65536 - width as u64;
                rt.array_new_memory(7, idx, end, 1, width).unwrap();
                rt.array_new_memory(7, idx, 65536, 0, width).unwrap();
                for (start, len) in [(end + 1, 1), (65537, 0), (1, u64::MAX), (u64::MAX, 1)] {
                    let before = rt.heap.used_values();
                    assert_eq!(
                        rt.array_new_memory(7, idx, start, len, width),
                        Err(Trap::MemoryOutOfBounds)
                    );
                    assert_eq!(rt.heap.used_values(), before);
                }
            }
        }
        assert_eq!(
            rt.array_new_memory(7, 2, 0, 0, 1),
            Err(Trap::MemoryOutOfBounds)
        );
        assert_eq!(
            rt.array_new_memory(7, 0, 0, 1, 3),
            Err(Trap::InvalidReference)
        );
    }
}

#[test]
fn table_arrays_retain_references_after_table_mutation() {
    use igata::{Limits, Runtime};
    let mut rt = Runtime::new(Limits::default(), 0, 0, 3, 3).unwrap();
    rt.add_table(3, 3).unwrap();
    for table in 0..=1 {
        let obj = rt.heap.struct_new(3, &[table as u128]).unwrap();
        rt.table_set_at(table, 1, obj).unwrap();
        let r = rt.array_new_table(5, table, 1, 2).unwrap();
        rt.table_set_at(table, 1, u64::MAX).unwrap();
        rt.heap.collect(&[r]).unwrap();
        assert_eq!(rt.heap.array_get(r, 0), Ok(obj as u128));
        assert_eq!(rt.heap.array_get(r, 1), Ok(u64::MAX as u128));
        assert_eq!(rt.heap.struct_get(obj, 0), Ok(table as u128));
        rt.array_new_table(5, table, 3, 0).unwrap();
        for (start, len) in [(4, 0), (3, 1), (2, u64::MAX), (u64::MAX, 2)] {
            assert_eq!(
                rt.array_new_table(5, table, start, len),
                Err(Trap::TableOutOfBounds)
            );
        }
    }
    assert_eq!(rt.array_new_table(5, 2, 0, 0), Err(Trap::TableOutOfBounds));
}

#[test]
fn prepared_component_arrays_retain_their_allocation_and_obey_heap_limits() {
    let mut heap = Heap::new(4099);
    let fields = vec![17_u128; 4096];
    let ptr = fields.as_ptr();
    let array = heap.aggregate_owned(8, true, fields).unwrap();
    assert_eq!(heap.array_slice(array, 0, 4096).unwrap().as_ptr(), ptr);
    assert_eq!(heap.used_values(), 4097);
    assert_eq!(
        heap.aggregate_owned(9, false, vec![0, 1]),
        Err(Trap::ResourceLimitExceeded)
    );
    assert_eq!(heap.used_values(), 4097);
    let obj = heap.aggregate_owned(9, false, vec![42]).unwrap();
    assert_eq!(heap.struct_get(obj, 0), Ok(42));
    assert_eq!(heap.used_values(), 4099);
    heap.collect(&[obj]).unwrap();
    assert_eq!(heap.used_values(), 2);
}
