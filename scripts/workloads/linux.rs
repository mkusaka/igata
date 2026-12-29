use igata_guest::{Instance, Limits};

#[test]
fn arithmetic_and_lazy_flags() {
    let mut cpu = Instance::new((), Limits::default()).unwrap();
    // Cross-checked against the same module instantiated in Node before reset.
    assert_eq!(cpu.export_add16(0xffff, 1).unwrap(), 0);
    assert_eq!(cpu.export_get_eflags().unwrap(), 0x55);
    assert_eq!(cpu.export_sub16(0, 1).unwrap(), 0xffff);
    assert_eq!(cpu.export_get_eflags().unwrap(), 0x95);
    assert_eq!(cpu.export_add16(0x7fff, 1).unwrap(), 0x8000);
    assert_eq!(cpu.export_get_eflags().unwrap(), 0x894);
    for byte in 0u8..=255 {
        assert_eq!(
            cpu.export_add16(0x100, byte.into()).unwrap(),
            0x100 + i32::from(byte)
        );
        assert_eq!(
            cpu.export_getpf().unwrap(),
            i32::from(byte.count_ones() % 2 == 0)
        );
    }
}

#[test]
fn scans_rotates_and_population_counts() {
    let mut cpu = Instance::new((), Limits::default()).unwrap();
    for x in [0i32, 1, -1, i32::MIN, i32::MAX, 0x12345678, 0x40_00_08_00] {
        assert_eq!(cpu.export_popcnt(x).unwrap(), x.count_ones() as i32);
        // For zero, the emulated implementation preserves the destination.
        let lo = if x == 0 { 7 } else { x.trailing_zeros() as i32 };
        let hi = if x == 0 {
            7
        } else {
            31 - x.leading_zeros() as i32
        };
        assert_eq!(cpu.export_bsf32(7, x).unwrap(), lo);
        assert_eq!(cpu.export_bsr32(7, x).unwrap(), hi);
        for n in 1..32 {
            assert_eq!(cpu.export_rol32(x, n).unwrap(), x.rotate_left(n as u32));
            assert_eq!(cpu.export_ror32(x, n).unwrap(), x.rotate_right(n as u32));
        }
    }
}
