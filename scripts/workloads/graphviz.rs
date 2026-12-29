use igata_guest::{Instance, Limits};

fn get(memory: &[u8], offset: usize) -> f64 {
    f64::from_le_bytes(memory[offset..offset + 8].try_into().unwrap())
}

#[test]
fn geometry_and_color() {
    let mut vm = Instance::new((), Limits::default()).unwrap();
    let p = 410_000;
    for size in [1.0_f64, 10.0, 512.0] {
        let points = [0., 0., size, size, size, 0., 0., size];
        for (i, x) in points.into_iter().enumerate() {
            let offset = p as usize + i * 8;
            vm.rt.memory[offset..offset + 8].copy_from_slice(&x.to_le_bytes());
        }
        assert_eq!(
            vm.export_line_intersect(p, p + 16, p + 32, p + 48, p + 64)
                .unwrap(),
            1
        );
        assert_eq!(get(&vm.rt.memory, p as usize + 64), size / 2.);
        assert_eq!(get(&vm.rt.memory, p as usize + 72), size / 2.);
    }
    vm.export_color_rgb_init(p, 255., 0., 0.).unwrap();
    vm.export_RGB2XYZ(p + 24, p).unwrap();
    for (i, v) in [41.24, 21.26, 1.93].into_iter().enumerate() {
        assert!((get(&vm.rt.memory, p as usize + 24 + 8 * i) - v).abs() < 1e-9);
    }
}
