use igata_guest::{ComponentCall, Instance, Limits};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let label = std::env::args().nth(1).expect("benchmark label");
    for count in [2, 64, 512] {
        let mut vm = Instance::new((), Limits::default()).unwrap();
        for i in 0..count {
            vm.invoke_component(&format!("node{i}#hold"), &[]).unwrap();
        }
        let tokens = [count - 2, count - 1].map(|i| {
            let name = format!("node{i}#resume");
            let ComponentCall::Pending(t) = vm.component_start(&name, &[]).unwrap() else {
                panic!("call should queue under backpressure")
            };
            t
        });
        let mut nanos = [0; 31];
        for sample in 0..nanos.len() + 5 {
            let start = Instant::now();
            for i in 0..1024 {
                let token = black_box(tokens[i & 1]);
                let call = vm.component_poll(token, false).unwrap();
                assert!(matches!(call, ComponentCall::Pending(t) if t == token));
            }
            let elapsed = start.elapsed().as_nanos();
            if sample >= 5 {
                nanos[sample - 5] = elapsed;
            }
        }
        nanos.sort_unstable();
        println!("{label} roots={count} median_ns={}", nanos[nanos.len() / 2]);
        for token in tokens {
            let call = vm.component_poll(token, true).unwrap();
            assert!(matches!(call, ComponentCall::Cancelled));
        }
    }
}
