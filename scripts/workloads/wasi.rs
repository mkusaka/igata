use igata_guest::{Instance, Limits, Trap, wasi::Wasi};
use std::sync::atomic::{AtomicU64, Ordering};

#[test]
fn command() {
    static NOW: AtomicU64 = AtomicU64::new(0);
    let host = Wasi::builder()
        .clock(|_| Some(NOW.fetch_add(15_000_000_000, Ordering::Relaxed)))
        .random(|data| {
            data.fill(7);
            true
        })
        .arg("guest")
        .stdin(b"(+ 21 21)\n")
        .build();
    let limits = Limits {
        fuel: 1_500_000_000,
        ..Limits::default()
    };
    let mut vm = Instance::new(host, limits).unwrap();
    let exit = vm.invoke("_start", &[]);
    assert!(matches!(exit, Ok(_) | Err(Trap::Exit(0))));
    let text = std::str::from_utf8(vm.host.stdout()).unwrap();
    let expected = match env!("IGATA_CASE") {
        "coremark" => &[
            "0xe714",
            "0x1fd7",
            "0x8e3a",
            "0xfcaf",
            "Correct operation validated.",
        ],
        "test-opt" => &[
            "Constructor OK",
            "Args: guest;",
            "2 + 0 = 2",
            "fib(20) = 6765",
            "=== done ===",
        ],
        _ => unreachable!(),
    };
    for check in expected {
        assert!(text.contains(check), "missing {check}");
    }
    assert!(vm.host.stderr().is_empty());
}
