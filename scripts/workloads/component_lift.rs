use igata_guest::{ComponentValue as V, Instance, Limits};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let label = std::env::args().nth(1).expect("benchmark label");
    let mut vm = Instance::new((), Limits::default()).unwrap();
    for (method, kind, chunk) in [
        ("compact-m32", "ascii", "a"),
        ("compact-m32", "latin", "âéüß"),
        ("utf16-m32", "ascii", "a"),
        ("utf16-m32", "bmp", "東京"),
        ("compact-m32", "astral", "🦀🚀"),
        ("compact-m32", "mixed", "東京🦀abcd"),
    ] {
        let text = chunk.repeat(65536 / chunk.len());
        let args = [V::String(text)];
        let prepare = format!("echo-{method}");
        let get = format!("get-{method}");
        let expected = vm.invoke_component(&prepare, &args).unwrap();
        assert_eq!(expected.as_ref(), Some(&args[0]));
        let mut nanos = [0; 31];
        for sample in 0..nanos.len() + 5 {
            vm.rt.limits.fuel = Limits::default().fuel;
            let start = Instant::now();
            for _ in 0..64 {
                let result = vm.invoke_component(black_box(&get), &[]).unwrap();
                assert_eq!(result, expected);
            }
            let elapsed = start.elapsed().as_nanos();
            if sample >= 5 {
                nanos[sample - 5] = elapsed;
            }
        }
        nanos.sort_unstable();
        println!(
            "{label} {method} {kind} median_ns={}",
            nanos[nanos.len() / 2]
        );
    }
}
