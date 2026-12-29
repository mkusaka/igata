use igata_guest::{Instance, Limits, Trap, wasi::Wasi};

#[test]
fn upstream_lua_scripts() {
    let mut failed = vec![];
    for case in [
        "math",
        "utf8",
        "events",
        "closure",
        "vararg",
        "goto",
        "constructs",
        "strings",
        "literals",
        "pm",
        "tpack",
        "nextvar",
        "sort",
        "coroutine",
        "locals",
        "calls",
        "errors",
        "bitwise",
        "gengc",
    ] {
        let path = format!("{case}.lua");
        let data = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join(&path),
        )
        .unwrap();
        let host = Wasi::builder()
            .arg("lua")
            .arg("-e")
            .arg("_soft=true; _port=true; Message=print; ARG=arg; package.path='./?.lua'")
            .arg(&path)
            .clock(|_| Some(1_700_000_000_000_000_000))
            .random(|buf| {
                buf.fill(5);
                true
            })
            .mount_readonly(&path, data)
            .unwrap()
            .mount_readonly("tracegc.lua", include_bytes!("tracegc.lua").to_vec())
            .unwrap()
            .mount_readonly("bwcoercion.lua", include_bytes!("bwcoercion.lua").to_vec())
            .unwrap()
            .build();
        let mut vm = Instance::new(
            host,
            Limits {
                fuel: 5_000_000_000,
                max_call_depth: 8192,
                ..Default::default()
            },
        )
        .unwrap();
        let result = vm.invoke("_start", &[]);
        let err = String::from_utf8_lossy(vm.host.stderr());
        if !matches!(result, Ok(_) | Err(Trap::Exit(0)))
            || !(err.is_empty() || (case == "locals" && err.bytes().all(|b| b == b'.')))
        {
            eprintln!("{case} {result:?} {err}");
            failed.push(case);
        } else {
            eprintln!("{case} OK");
        }
    }
    assert!(failed.is_empty(), "failed {failed:?}");
}
