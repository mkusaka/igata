use igata_guest::{ComponentValue as V, Instance, Limits};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let label = std::env::args().nth(1).expect("benchmark label");
    let mut vm = Instance::new((), Limits::default()).unwrap();
    let numbers = (i16::MIN..=i16::MAX).map(|n| V::Signed(i64::from(n)));
    let bytes = (0..=u8::MAX).cycle().take(65536);
    let numbers = V::List(numbers.collect());
    let bytes = V::Bytes(bytes.collect());
    let text = "aé🌲x".repeat(8192);
    for (export, value) in [
        ("numbers", numbers.clone()),
        ("bytes", bytes.clone()),
        ("text", V::String(text.clone())),
        ("wide", V::String(text.clone())),
        ("linear-numbers", numbers),
        ("linear-bytes", bytes),
        ("linear-text", V::String(text.clone())),
        ("linear-wide", V::String(text)),
    ] {
        let args = [value];
        let mut nanos = [0; 31];
        for sample in 0..nanos.len() + 5 {
            vm.rt.collect(&[]).unwrap();
            let start = Instant::now();
            let result = vm.invoke_component(export, black_box(&args)).unwrap();
            let elapsed = start.elapsed().as_nanos();
            assert_eq!(result.as_ref(), Some(&args[0]));
            if sample >= 5 {
                nanos[sample - 5] = elapsed;
            }
        }
        nanos.sort_unstable();
        println!("{label} {export} median_ns={}", nanos[nanos.len() / 2]);
    }
}
