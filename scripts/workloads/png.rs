use igata_guest::{Instance, Limits, wasi::Wasi};

// Indexed 8x5 image. Row y uses filter y. Two IDAT chunks share a zlib stream.
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82,
    0, 0, 0, 8, 0, 0, 0, 5, 8, 3, 0, 0, 0, 79, 79, 93,
    103, 0, 0, 0, 12, 80, 76, 84, 69, 7, 9, 19, 20, 100, 255, 255,
    0, 90, 50, 120, 150, 88, 15, 157, 0, 0, 0, 0, 4, 116, 82, 78,
    83, 0, 85, 171, 255, 185, 21, 0, 110, 0, 0, 0, 5, 73, 68, 65,
    84, 120, 156, 21, 196, 193, 43, 160, 45, 44, 0, 0, 0, 33, 73, 68,
    65, 84, 1, 0, 32, 12, 2, 49, 14, 220, 127, 99, 169, 245, 145, 72,
    96, 39, 34, 165, 248, 218, 35, 190, 70, 234, 108, 156, 1, 214, 125, 207,
    18, 11, 26, 233, 188, 176, 134, 0, 0, 0, 0, 73, 69, 78, 68, 174,
    66, 96, 130,
];

#[test]
fn indexed_png_filters_and_transparency() {
    let mut vm = Instance::new(Wasi::default(), Limits::default()).unwrap();
    vm.export__initialize().unwrap();
    let input = vm.export_png_input().unwrap() as usize;
    assert_ne!(input, 0);
    vm.rt.memory[input..input + PNG.len()].copy_from_slice(PNG);
    let len = PNG.len() as i32;
    assert_eq!(vm.export_png_decode(257).unwrap(), 0);
    vm.rt.memory[input] ^= 1;
    assert_eq!(vm.export_png_decode(len).unwrap(), 0);
    vm.rt.memory[input] ^= 1;

    let palette = [[7u8, 9, 19, 0], [20, 100, 255, 85], [255, 0, 90, 171], [50, 120, 150, 255]];
    for _ in 0..2 {
        let output = vm.export_png_decode(len).unwrap() as usize;
        assert_ne!(output, 0);
        for y in 0..5 {
            for x in 0..8 {
                let index = (x * x + x * y + 3 * y + x / 2) % 4;
                let pos = output + 4 * (8 * y + x);
                assert_eq!(&vm.rt.memory[pos..pos + 4], &palette[index], "pixel {x}, {y}");
            }
        }
    }
}
