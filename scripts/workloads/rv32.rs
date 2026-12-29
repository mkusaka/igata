//! Execute the translated RV32 CPU until Linux runs a user-space shell.
use igata_guest::{Instance, Limits};
use std::time::{Duration, Instant};

#[test]
fn linux_to_shell() {
    let kernel = std::fs::read(std::env::var_os("IGATA_KERNEL").unwrap()).unwrap();
    assert!(kernel.len() < (64 << 20) - 16384);
    let limits = Limits {
        max_pages: 1100,
        fuel: 100_000_000_000,
        deadline: Some(Instant::now() + Duration::from_secs(120)),
        ..Limits::default()
    };
    let mut vm = Instance::new((), limits).unwrap();
    let ram = vm.export_ram().unwrap() as usize;
    let uart = vm.export_serial().unwrap() as usize;
    vm.rt.memory[ram..ram + kernel.len()].copy_from_slice(&kernel);
    vm.export_boot().unwrap();
    let mut sent = false;
    let mut previous = 0;
    for step in 1..=768 {
        assert_eq!(vm.export_step(), Ok(0));
        let len = vm.export_output_size().unwrap() as usize;
        if previous == len {
            continue;
        }
        assert!((previous..=65536).contains(&len));
        previous = len;
        let text = String::from_utf8_lossy(&vm.rt.memory[uart..uart + len]);
        if !sent && text.contains("# ") {
            assert!(text.contains("Linux version 6.1.14"));
            assert!(text.contains("Run /bin/sh as init process"));
            vm.export_send_command().unwrap();
            sent = true;
        } else if sent && text.lines().any(|line| line == "Linux") {
            assert!(text.lines().any(|line| line == "IGATA-42"));
            println!("Linux 6.1.14 shell ran arithmetic and uname in {step} CPU batches");
            return;
        }
    }
    panic!("no user-space result in the instruction budget");
}
