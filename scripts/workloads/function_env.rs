//! Install a fixed function repeatedly, then cycle through 4096 distinct bodies.
use igata_guest::{Instance, Limits};
use std::{hint::black_box, time::Instant};
fn main() {
    for varied in [false, true] {
        let mut samples = Vec::new();
        for _ in 0..9 {
            let mut vm = Instance::new((), Limits::default()).unwrap();
            let mut body = vec![0, 32, 0];
            for _ in 0..20 {
                body.extend([65, 1, 106]);
            }
            body.push(11);
            vm.rt.memory[..body.len()].copy_from_slice(&body);
            let start = Instant::now();
            for i in 0..12000 {
                if varied {
                    vm.rt.memory[4] = i as u8 & 63;
                    vm.rt.memory[7] = (i >> 6) as u8 & 63;
                }
                vm.export_install(0, black_box(body.len()) as i32).unwrap();
            }
            samples.push(start.elapsed().as_micros());
            let expected = if varied {
                18 + (11999 & 63) + ((11999 >> 6) & 63)
            } else {
                20
            };
            assert_eq!(vm.export_apply(0, 0), Ok(expected));
        }
        samples.sort();
        println!(
            "varied={varied}, median={}us, samples={samples:?}",
            samples[4]
        );
    }
}
