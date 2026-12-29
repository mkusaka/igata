use igata_guest::{Instance, Limits, Trap, wasi::Wasi};

#[test]
fn evaluate_python() {
    let guest = "try:\n  raise ValueError(3)\nexcept ValueError as e:\n  print(sum(i*i for i in range(4)), e.args[0])";
    let host = Wasi::builder()
        .arg("micropython")
        .arg("-c")
        .arg(guest)
        .clock(|_| Some(0))
        .random(|b| {
            b.fill(1);
            true
        })
        .build();
    let mut vm = Instance::new(
        host,
        Limits {
            fuel: 1_000_000_000,
            ..Limits::default()
        },
    )
    .unwrap();
    let result = vm.invoke("_start", &[]);
    let out = String::from_utf8_lossy(vm.host.stdout());
    let err = String::from_utf8_lossy(vm.host.stderr());
    assert!(
        matches!(result, Ok(_) | Err(Trap::Exit(0))),
        "{result:?} {out:?} {err:?}"
    );
    assert_eq!(out.trim(), "14 3", "{err}");
    assert!(err.is_empty(), "{err}");
}
