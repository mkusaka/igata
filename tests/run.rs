use std::process::{Command, Output};

const IO: &str = "tests/guests/io.wat";
const COUNTER: &str = "tests/guests/counter.wat";

fn igata(args: &[&str], success: bool) -> Output {
    let out = Command::new(env!("CARGO_BIN_EXE_igata"))
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        out.status.success(),
        success,
        "{args:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

#[test]
fn wasi_echo_receives_only_explicit_input_and_environment() {
    let out = igata(
        &[
            "run",
            IO,
            "--arg",
            "echo",
            "--env",
            "X=1",
            "--stdin",
            "it works",
            "--hard-timeout-ms",
            "5000",
        ],
        true,
    );
    assert_eq!(out.stdout, b"it works");
}

#[test]
fn wasi_mount_reads_snapshot() {
    let out = igata(
        &[
            "run",
            IO,
            "mount",
            "--mount",
            "test=tests/guests/counter.wat",
        ],
        true,
    );
    assert_eq!(out.stdout, &include_bytes!("guests/counter.wat")[..32]);
}

#[test]
fn wasi_output_limit_returns_guest_errno() {
    let out = igata(
        &[
            "run",
            IO,
            "--arg",
            "echo",
            "--env",
            "X=1",
            "--stdin",
            "hi",
            "--output-limit",
            "1",
        ],
        false,
    );
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("Exit(51)"));
}

#[test]
fn infinite_loop_hits_fuel_limit() {
    let out = igata(
        &[
            "run",
            COUNTER,
            "spin",
            "--fuel",
            "10",
            "--timeout-ms",
            "1000",
        ],
        false,
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("FuelExhausted"));
}

#[test]
fn zero_deadline_traps_before_guest_initialization() {
    let out = igata(&["run", COUNTER, "count", "1", "--timeout-ms", "0"], false);
    assert!(String::from_utf8_lossy(&out.stderr).contains("DeadlineExceeded"));
}

#[test]
fn bench_reuses_one_instance_and_reports_separate_timings() {
    let out = igata(
        &["bench", COUNTER, "count", "0x2", "--iterations", "10"],
        true,
    );
    assert_eq!(out.stdout, b"[20]\n");
    let report = String::from_utf8_lossy(&out.stderr);
    for key in [
        "generate_us=",
        "build_us=",
        "init_ns=",
        "calls=10 ",
        "elapsed_ns=",
        "ns_per_call=",
    ] {
        assert!(report.contains(key), "{report}");
    }
}

#[test]
fn malformed_options_fail_before_compilation() {
    for args in [
        &["run", "missing", "--pages", "-1"][..],
        &["run", "missing", "--fuel"],
        &["run", "missing", "--env", "oops"],
        &["run", "missing", "--mount", "oops"],
        &["bench", "missing", "--iterations", "0"],
        &["run", "missing", "--unknown", "1"],
        &["run", "missing", "count", "0xinvalid"],
    ] {
        let out = igata(args, false);
        let message = String::from_utf8_lossy(&out.stderr);
        assert!(!message.is_empty());
        assert!(!message.contains("No such file"), "{message}");
    }
}

#[test]
#[ignore = "requires the wasm32-unknown-unknown Rust target"]
fn compiled_rust_guest_transforms_multiple_stdin_buffers() {
    let dir = std::env::temp_dir().join(format!("igata-guest-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let wasm = dir.join("uppercase.wasm");
    let status = Command::new("rustc")
        .args([
            "--edition=2024",
            "--target",
            "wasm32-unknown-unknown",
            "--crate-type=cdylib",
            "-C",
            "opt-level=s",
            "-C",
            "strip=symbols",
            "tests/guests/uppercase.rs",
            "-o",
        ])
        .arg(&wasm)
        .status()
        .unwrap();
    assert!(status.success());
    let input = "Hello, WASI! ".repeat(70);
    let result = igata(&["run", wasm.to_str().unwrap(), "--stdin", &input], true);
    assert_eq!(result.stdout, input.to_ascii_uppercase().as_bytes());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn watchdog_reaps_spinning_guest_and_cleans_build_directory() {
    let dir = std::env::temp_dir().join(format!("igata-watchdog-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_igata"))
        .env("TMPDIR", &dir)
        .env("TEMP", &dir)
        .args([
            "run",
            COUNTER,
            "spin",
            "--fuel",
            "18446744073709551615",
            "--hard-timeout-ms",
            "25",
            "--timeout-ms",
            "3000",
        ])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("guest hard timeout expired"), "{stderr}");
    assert!(!std::fs::read_dir(&dir).unwrap().any(|f| {
        f.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("igata-run-")
    }));
    std::fs::remove_dir_all(dir).unwrap();
}
