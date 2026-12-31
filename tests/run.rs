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
fn wasi_directory_mount_snapshots_nested_files() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("igata-mount-tree-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let tree = dir.join("tree");
    fs::create_dir_all(tree.join("b/empty")).unwrap();
    fs::write(tree.join("b/c"), b"snapshot").unwrap();
    let guest = dir.join("guest.wat");
    let wat = include_str!("guests/io.wat")
        .replace("\"test\"", "\"a/b/c\"")
        .replace(
            "i32.const 32 i32.const 4 i32.const 0",
            "i32.const 32 i32.const 5 i32.const 0",
        );
    fs::write(&guest, wat).unwrap();
    let guest = guest.to_str().unwrap();
    let mount = format!("a={}", tree.display());
    let args = ["run", guest, "mount", "--mount-dir", &mount];
    assert_eq!(igata(&args, true).stdout, b"snapshot");
    let out = igata(
        &[
            "run",
            guest,
            "mount",
            "--mount-dir",
            &mount,
            "--scratch",
            "7",
        ],
        false,
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("directory snapshot rejected"));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(guest, tree.join("b/link")).unwrap();
        let out = igata(&args, false);
        assert!(String::from_utf8_lossy(&out.stderr).contains("without links or special files"));
        assert!(out.stdout.is_empty());
    }
    fs::remove_dir_all(dir).unwrap();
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
    let dir = std::env::temp_dir().join(format!("igata-bench-profile-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let profile = dir.join("profile");
    let out = igata(
        &[
            "bench",
            COUNTER,
            "count",
            "0x2",
            "--iterations",
            "10",
            "--profile-funcs",
            profile.to_str().unwrap(),
        ],
        true,
    );
    assert_eq!(std::fs::read_to_string(profile).unwrap(), "0 10\n");
    std::fs::remove_dir_all(dir).unwrap();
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
        &["run", "missing", "--stdin", "a", "--stdin-file", "b"],
        &["run", "missing", "--env", "oops"],
        &["run", "missing", "--mount", "oops"],
        &["run", "missing", "--mount-dir", "=tree"],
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

#[test]
fn function_profiles_rank_calls_exclude_zeroes_and_never_overwrite() {
    let dir = std::env::temp_dir().join(format!("igata-profile-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let wat = dir.join("calls.wat");
    std::fs::write(
        &wat,
        r#"(module
      (func $a (export "a") (param i32) (result i32) local.get 0 i32.const 1 i32.add)
      (func $b (param i32) (result i32) local.get 0 call $a call $a)
      (func (export "unused") i32.const 1 call $b drop)
      (func (export "top") (result i32) i32.const 4 call $b))"#,
    )
    .unwrap();
    let profile = dir.join("profile");
    let args = [
        "run",
        wat.to_str().unwrap(),
        "top",
        "--profile-funcs",
        profile.to_str().unwrap(),
    ];
    let out = igata(&args, true);
    assert_eq!(out.stdout, b"[6]\n");
    let expected = "0 2\n1 1\n3 1\n";
    assert_eq!(std::fs::read_to_string(&profile).unwrap(), expected);
    let refused = igata(&args, false);
    assert!(String::from_utf8_lossy(&refused.stderr).contains("already exists"));
    assert_eq!(std::fs::read_to_string(&profile).unwrap(), expected);
    let optimized = dir.join("optimized");
    let compile = [
        "compile",
        wat.to_str().unwrap(),
        "--hot-funcs",
        profile.to_str().unwrap(),
        "-o",
        optimized.to_str().unwrap(),
    ];
    igata(&compile, true);
    let generated = std::fs::read_to_string(optimized.join("src/part0.rs")).unwrap();
    assert!(generated.contains("#[cold]"));
    std::fs::write(&profile, "99 10\n").unwrap();
    let error = igata(&compile, false);
    assert!(String::from_utf8_lossy(&error.stderr).contains("unknown function"));
    assert_eq!(
        std::fs::read_to_string(optimized.join("src/part0.rs")).unwrap(),
        generated
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn stdin_snapshot_preserves_non_utf8_and_embedded_nul() {
    let dir = std::env::temp_dir().join(format!("igata-stdin-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("bytes");
    let bytes = [255, 0, 10, 0, 128, 1];
    std::fs::write(&file, bytes).unwrap();
    let out = igata(
        &[
            "run",
            IO,
            "--arg",
            "echo",
            "--env",
            "X=1",
            "--stdin-file",
            file.to_str().unwrap(),
        ],
        true,
    );
    assert_eq!(out.stdout, bytes);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn wasi_socket_imports_deny_without_changing_guest_memory() {
    let out = igata(&["run", "tests/guests/wasi-sockets-denied.wat"], true);
    assert!(out.stdout.is_empty());
}

#[test]
fn wasi_socket_imports_reject_wrong_result_before_start() {
    let dir = std::env::temp_dir().join(format!("igata-socket-abi-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    for (name, arity) in [
        ("sock_accept", 3),
        ("sock_recv", 6),
        ("sock_send", 5),
        ("sock_shutdown", 2),
    ] {
        let path = dir.join(format!("{name}.wat"));
        let params = "i32 ".repeat(arity);
        std::fs::write(
            &path,
            format!(
                r#"(module
          (import "wasi_snapshot_preview1" "{name}" (func (param {params}) (result i64)))
          (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
          (start $init)
          (func $init i32.const 7 call $exit)
          (func (export "_start")))"#
            ),
        )
        .unwrap();
        let out = igata(&["run", path.to_str().unwrap()], false);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("InvalidArguments"), "{name}: {stderr}");
        assert!(!stderr.contains("Exit(7)"), "{name}: {stderr}");
        assert!(out.stdout.is_empty());
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn wasi_standard_unsupported_imports_return_enosys_without_memory_effect() {
    let out = igata(&["run", "tests/guests/wasi-unsupported-typed.wat"], true);
    assert!(out.stdout.is_empty());
}

#[test]
fn wasi_standard_unsupported_imports_reject_wrong_result_before_start() {
    let dir = std::env::temp_dir().join(format!("igata-unsupported-abi-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    for (name, params) in [
        ("fd_renumber", "i32 i32"),
        ("fd_filestat_set_times", "i32 i64 i64 i32"),
        ("path_filestat_set_times", "i32 i32 i32 i32 i64 i64 i32"),
        ("path_link", "i32 i32 i32 i32 i32 i32 i32"),
        ("path_readlink", "i32 i32 i32 i32 i32 i32"),
        ("path_symlink", "i32 i32 i32 i32 i32"),
    ] {
        let path = dir.join(format!("{name}.wat"));
        std::fs::write(
            &path,
            format!(
                r#"(module
          (import "wasi_snapshot_preview1" "{name}" (func (param {params}) (result i64)))
          (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
          (start $init)
          (func $init i32.const 7 call $exit)
          (func (export "_start")))"#
            ),
        )
        .unwrap();
        let out = igata(&["run", path.to_str().unwrap()], false);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("InvalidArguments"), "{name}: {stderr}");
        assert!(!stderr.contains("Exit(7)"), "{name}: {stderr}");
        assert!(out.stdout.is_empty());
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn malformed_wasi_import_is_rejected_before_start_side_effects() {
    let dir = std::env::temp_dir().join(format!("igata-abi-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("bad.wat");
    std::fs::write(
        &path,
        r#"(module
        (import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32)))
        (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
        (start $init)
        (func $init i32.const 7 call $exit)
        (func (export "_start")))"#,
    )
    .unwrap();
    let out = igata(&["run", path.to_str().unwrap()], false);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("InvalidArguments"), "{stderr}");
    assert!(!stderr.contains("Exit(7)"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "requires wasm32-unknown-unknown and Node"]
fn generated_tables_reject_wide_handles_on_32_bit_targets() {
    use std::{fs, path::Path};
    let dir = std::env::temp_dir().join(format!("igata-tables32-{}", std::process::id()));
    igata::compile(Path::new("tests/guests/tables.wat"), &dir).unwrap();
    let manifest = dir.join("Cargo.toml");
    let mut cargo = fs::read_to_string(&manifest).unwrap();
    cargo.push_str("\n[[example]]\nname = \"check32\"\ncrate-type = [\"cdylib\"]\n");
    fs::write(&manifest, cargo).unwrap();
    fs::create_dir(dir.join("examples")).unwrap();
    fs::write(
        dir.join("examples/check32.rs"),
        concat!(
            include_str!("fixtures/tables.in"),
            "\n#[unsafe(no_mangle)] pub extern \"C\" fn check32() { main() }\n"
        ),
    )
    .unwrap();
    let status = Command::new(env!("CARGO"))
        .args([
            "build",
            "--offline",
            "--quiet",
            "-j1",
            "--target",
            "wasm32-unknown-unknown",
            "--example",
            "check32",
            "--manifest-path",
        ])
        .arg(&manifest)
        .env_remove("CARGO_TARGET_DIR")
        .status()
        .unwrap();
    assert!(status.success());
    let script = r#"
        const m = new WebAssembly.Module(require('fs').readFileSync(process.argv[1]));
        new WebAssembly.Instance(m).exports.check32();
    "#;
    let status = Command::new("node")
        .args(["-e", script])
        .arg(dir.join("target/wasm32-unknown-unknown/debug/examples/check32.wasm"))
        .status()
        .unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(status.success());
}
