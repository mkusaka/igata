use igata_guest::{Instance, Limits, Trap, wasi::Wasi};

#[test]
fn lisp_repl() {
    for (expr, value) in [
        ("(+ 21 21)", "42"),
        ("(let* (x 7 y 8) (* x y))", "56"),
        ("(map (fn* (x) (* x x)) (list 3 4))", "(9 16)"),
    ] {
        let host = Wasi::builder()
            .clock(|_| Some(0))
            .random(|data| {
                data.fill(7);
                true
            })
            .arg("mal")
            .stdin(format!("{expr}\n"))
            .build();
        let mut vm = Instance::new(host, Limits::default()).unwrap();
        let result = vm.invoke("_start", &[]);
        let stdout = std::str::from_utf8(vm.host.stdout()).unwrap();
        assert!(
            matches!(result, Ok(_) | Err(Trap::Exit(0))),
            "{result:?} {stdout}"
        );
        assert!(stdout.contains(&format!("user> {value}\n")), "{stdout}");
        assert!(vm.host.stderr().is_empty());
    }
}
