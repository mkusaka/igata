use igata_guest::{Instance, Limits, wasi::Wasi};

fn host() -> Wasi {
    Wasi::builder()
        .arg("starling")
        .arg("hello.js")
        .env("SOURCE_NAME", "hello.js")
        .env("STARLINGMONKEY_CONFIG", "hello.js")
        .clock(|_| Some(1_700_000_000_000_000_000))
        .random(|b| {
            b.fill(61);
            true
        })
        .mount_readonly("hello.js", include_bytes!("engine.js").to_vec())
        .unwrap()
        .build()
}
#[test]
fn evaluates_source_during_initialization() {
    let mut vm = Instance::new(
        host(),
        Limits {
            max_pages: 8192,
            max_call_depth: 4096,
            fuel: 40_000_000_000,
            ..Default::default()
        },
    )
    .unwrap();
    for name in ["_initialize", "wizer-initialize"] {
        let result = vm.invoke(name, &[]);
        assert_eq!(
            result,
            Ok(vec![]),
            "{name}: {}",
            String::from_utf8_lossy(vm.host.stderr())
        );
    }
    assert_eq!(vm.export_check_init(), Ok(0));
    assert_eq!(vm.host.stdout(), b"SpiderMonkey 42\n");
}
