use igata_guest::{Instance, Limits, Trap, wasi::Wasi};
use std::{hint::black_box, time::Instant};

fn main() {
    let profile = std::env::var_os("IGATA_TRAIN");
    let mut samples = Vec::new();
    let count = if profile.is_some() { 1 } else { 24 };
    for trial in 0..count {
        let n = if profile.is_some() {
            2500
        } else {
            50_000 + trial
        };
        let program =
            format!("local s=0; for k=1,{n} do s=(s+((k*37)~(s>>3)))%1000000007 end; print(s)");
        let host = Wasi::builder()
            .arg("lua")
            .arg("-e")
            .arg(&program)
            .clock(|_| Some(1_700_000_000_000_000_000))
            .random(|bytes| {
                bytes.fill(7);
                true
            })
            .build();
        let mut vm = Instance::new(
            host,
            Limits {
                fuel: u64::MAX,
                ..Limits::default()
            },
        )
        .unwrap();
        let start = Instant::now();
        let result = black_box(vm.invoke("_start", &[]));
        let elapsed = start.elapsed().as_nanos();
        assert!(matches!(result, Ok(_) | Err(Trap::Exit(0))), "{result:?}");
        assert!(
            vm.host.stderr().is_empty(),
            "{}",
            String::from_utf8_lossy(vm.host.stderr())
        );
        let expected = (1..=n).fold(0u64, |s, k| (s + ((k * 37) ^ (s >> 3))) % 1_000_000_007);
        assert_eq!(vm.host.stdout(), format!("{expected}\n").as_bytes());
        if let Some(path) = &profile {
            use std::io::Write;
            let mut file = std::fs::File::create_new(path).unwrap();
            for (id, &calls) in vm.rt.function_counts.iter().enumerate() {
                if calls > 0 {
                    writeln!(file, "{id} {calls}").unwrap();
                }
            }
        } else if trial >= 3 {
            samples.push(elapsed);
        }
    }
    if !samples.is_empty() {
        samples.sort_unstable();
        println!(
            "Median Lua invocation {:.3} ms",
            samples[samples.len() / 2] as f64 / 1e6
        );
    }
}
