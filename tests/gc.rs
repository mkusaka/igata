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
