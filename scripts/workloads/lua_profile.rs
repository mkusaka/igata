use igata_guest::{Instance, Limits, Trap, wasi::Wasi};
use std::{hint::black_box, time::Instant};

fn main() {
    let profile = std::env::var_os("IGATA_TRAIN");
    const WARMUPS: usize = 3;
    const SAMPLES: usize = 101;
    let training = profile.is_some();
    let count = if training { 1 } else { WARMUPS + SAMPLES };
    let n = if training { 2500 } else { 50_000 };
    let program =
        format!("local s=0; for k=1,{n} do s=(s+((k*37)~(s>>3)))%1000000007 end; print(s)");
    let expected = (1..=n).fold(0u64, |s, k| (s + ((k * 37) ^ (s >> 3))) % 1_000_000_007);
    let expected_stdout = format!("{expected}\n");
    let mut first_init = None;
    let mut samples = Vec::with_capacity(if training { 0 } else { SAMPLES });
    for trial in 0..count {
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
        let limits = Limits {
            fuel: u64::MAX,
            ..Limits::default()
        };
        let init_start = (!training && trial == 0).then(Instant::now);
        let vm = Instance::new(host, limits);
        if let Some(start) = init_start {
            first_init = Some(start.elapsed().as_nanos());
        }
        let mut vm = vm.unwrap();
        let start = Instant::now();
        let result = black_box(vm.invoke("_start", &[]));
        let elapsed = start.elapsed().as_nanos();
        assert!(matches!(result, Ok(_) | Err(Trap::Exit(0))), "{result:?}");
        assert!(
            vm.host.stderr().is_empty(),
            "{}",
            String::from_utf8_lossy(vm.host.stderr())
        );
        assert_eq!(vm.host.stdout(), expected_stdout.as_bytes());
        if let Some(path) = &profile {
            use std::io::Write;
            let mut file = std::fs::File::create_new(path).unwrap();
            for (id, &calls) in vm.rt.function_counts.iter().enumerate() {
                if calls > 0 {
                    writeln!(file, "{id} {calls}").unwrap();
                }
            }
        } else if trial >= WARMUPS {
            samples.push(elapsed);
        }
    }
    if !training {
        assert_eq!(samples.len(), SAMPLES);
        samples.sort_unstable();
        let percentile = |p: usize| samples[(p * samples.len()).div_ceil(100) - 1];
        let first_init = first_init.unwrap();
        println!(
            "lua_runtime {first_init} {WARMUPS} {SAMPLES} {} {} {}",
            percentile(50),
            percentile(95),
            percentile(99),
        );
    }
}
