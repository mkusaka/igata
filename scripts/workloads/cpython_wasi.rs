//! Exercise the real CPython interpreter with an explicit, read-only standard library.
use igata_guest::{Instance, Limits, Trap, wasi::Wasi};

#[path = "python-sandbox.rs"]
mod python_sandbox;

fn host(program: &str, input: &[u8]) -> Wasi {
    let mut wasi = Wasi::builder()
        .arg("python")
        .arg("-B")
        .arg("-S")
        .arg("-c")
        .arg(program)
        .stdin(input)
        .env("PYTHONHOME", "/")
        .env("PYTHONHASHSEED", "1")
        .env("PYTHONUTF8", "1")
        .clock(|_| Some(1_000_000_000))
        .random(|buf| {
            buf.fill(7);
            true
        })
        .mount_readonly("lib/python3.15/lib-dynload/.empty", vec![])
        .unwrap();
    macro_rules! module {
        ($($name:literal),+ $(,)?) => {$(
            wasi = wasi.mount_readonly(
                concat!("lib/python3.15/",$name,".py"),
                include_bytes!(concat!("lib/python3.15/",$name,".py")).to_vec(),
            ).unwrap();
        )+};
    }
    module!(
        "collections/__init__",
        "copyreg",
        "encodings/__init__",
        "encodings/aliases",
        "encodings/utf_8",
        "enum",
        "functools",
        "json/__init__",
        "json/decoder",
        "json/encoder",
        "json/scanner",
        "keyword",
        "operator",
        "re/__init__",
        "re/_casefix",
        "re/_compiler",
        "re/_constants",
        "re/_parser",
        "reprlib",
        "types"
    );
    wasi.build()
}

#[test]
fn run_cpython() {
    let limits = Limits {
        max_pages: 2048,
        max_call_depth: 4096,
        fuel: 10_000_000_000,
        ..Limits::default()
    };
    let mut vm = Instance::new(host(include_str!("program.py"), &[]), limits).unwrap();
    let result = vm.invoke("_start", &[]);
    let err = String::from_utf8_lossy(vm.host.stderr());
    assert!(
        matches!(result, Ok(_) | Err(Trap::Exit(0))),
        "{result:?}: {err}"
    );
    assert_eq!(
        vm.host.stdout(),
        b"{\"name\": \"cpython\", \"range_sum\": 499500, \"values\": [0, 1, 8, 27, 64]}\n",
        "{err}"
    );
    assert!(err.is_empty(), "{err}");
}

#[test]
fn sandboxed_python_eval() -> Result<(), String> {
    let python = python_sandbox::Python::sandboxed()
        .memory_limit(128 * 1024 * 1024)
        .fuel(10_000_000_000)
        .build()?;
    assert_eq!(python.eval("sum(range(1000))")?, "499500");

    let no_fuel = python_sandbox::Python::sandboxed().fuel(0).build()?;
    let error = no_fuel.eval("sum(range(1000))").unwrap_err();
    assert!(error.contains("FuelExhausted"), "{error}");

    let one_page = python_sandbox::Python::sandboxed()
        .memory_limit(65_536)
        .build()?;
    let error = one_page.eval("sum(range(1000))").unwrap_err();
    assert!(error.contains("ResourceLimitExceeded"), "{error}");
    Ok(())
}
