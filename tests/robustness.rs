//! Repeatable boundary-value checks. Fixed seeds make CI failures reproducible.
use igata::{Host, Trap, wasi::Wasi};
use std::fs;

fn random(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

#[test]
fn successful_core_imports_check_cancellation_before_return() {
    let dir = std::env::temp_dir().join(format!("igata-core-import-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("guest.wat");
    let guest = dir.join("guest");
    fs::write(
        &input,
        r#"(module
            (import "host" "scalar" (func $scalar (result i32)))
            (import "host" "vector" (func $vector (result v128)))
            (memory 1)
            (export "direct-scalar" (func $scalar))
            (export "direct-vector" (func $vector))
            (func (export "tail-scalar") (result i32) return_call $scalar)
            (func (export "tail-vector") (result v128) return_call $vector))"#,
    )
    .unwrap();
    igata::compile(&input, &guest).unwrap();
    fs::write(
        guest.join("src/main.rs"),
        include_str!("fixtures/core-import-interrupt.in"),
    )
    .unwrap();
    let status = std::process::Command::new(env!("CARGO"))
        .args(["run", "--offline", "--quiet", "-j1", "--manifest-path"])
        .arg(guest.join("Cargo.toml"))
        .status()
        .unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(status.success());
}

#[test]
fn wasi_rejects_wrong_arities_and_handles_boundary_arguments() {
    const IMPORTS: &[(usize, &str)] = &[
        (0, "sched_yield"),
        (1, "proc_exit fd_close fd_sync fd_datasync"),
        (
            2,
            "args_get args_sizes_get environ_get environ_sizes_get random_get clock_res_get fd_prestat_get fd_fdstat_get fd_filestat_get fd_tell fd_filestat_set_size fd_fdstat_set_flags",
        ),
        (
            3,
            "fd_prestat_dir_name clock_time_get fd_allocate path_create_directory path_remove_directory path_unlink_file fd_fdstat_set_rights",
        ),
        (4, "fd_read fd_write fd_seek fd_advise poll_oneoff"),
        (5, "fd_pread fd_pwrite path_filestat_get fd_readdir"),
        (6, "path_rename"),
        (9, "path_open"),
    ];
    const MODULE: &str = "wasi_snapshot_preview1";
    let mut state = 0x1234abcd5678ef90;
    let values = [
        0,
        1,
        2,
        3,
        4,
        7,
        8,
        12,
        32,
        63,
        64,
        127,
        128,
        1024,
        u32::MAX as u64,
        u64::MAX,
    ];
    let mut template = Wasi::builder()
        .arg("run")
        .env("A", "B")
        .stdin(vec![1; 64])
        .scratch(96)
        .output_limit(64)
        .clock(|_| Some(1))
        .random(|bytes| {
            bytes.fill(7);
            true
        })
        .mount_readonly("locked", vec![1, 2, 3])
        .unwrap();
    let mut init = [0; 16];
    init[0] = b'x';
    assert_eq!(
        template.call(
            MODULE,
            "path_open",
            &[3, 0, 0, 1, 1, 0x6001ef, 0, 0, 4],
            &mut init
        ),
        Ok(vec![0])
    );
    for &(arity, group) in IMPORTS {
        for name in group.split_ascii_whitespace() {
            let mut w = template.clone();
            let mut bytes = [0; 128];
            assert_eq!(
                w.call(MODULE, name, &vec![0; arity + 1], &mut bytes),
                Err(Trap::InvalidArguments)
            );
            if arity > 0 {
                assert_eq!(
                    w.call(MODULE, name, &vec![0; arity - 1], &mut bytes),
                    Err(Trap::InvalidArguments)
                );
            }
            for case in 0..512 {
                let mut args = [0; 9];
                for v in &mut args[..arity] {
                    let n = random(&mut state);
                    *v = if n & 31 == 0 {
                        n
                    } else {
                        values[n as usize % values.len()]
                    };
                }
                if arity > 0 && case % 2 == 0 {
                    args[0] = if name.starts_with("path_") { 3 } else { 4 };
                }
                if case % 3 == 0 {
                    bytes.fill(0);
                    bytes[0] = b'x';
                } else {
                    for b in &mut bytes {
                        *b = random(&mut state) as u8;
                    }
                }
                let len = if case % 2 == 0 {
                    128
                } else {
                    random(&mut state) as usize % 128
                };
                let result = w.call(MODULE, name, &args[..arity], &mut bytes[..len]);
                match result {
                    Ok(v) => assert_eq!(v.len(), 1, "{name}"),
                    Err(Trap::Exit(_)) if name == "proc_exit" => (),
                    other => panic!("{name} case {case}: {other:?}"),
                }
                assert!(w.stdout().len() + w.stderr().len() <= 64);
                assert_eq!(w.file("locked"), Some(&[1, 2, 3][..]));
                assert!(w.file("x").is_none_or(|f| f.len() <= 93));
            }
        }
    }
}

#[test]
fn malformed_inputs_fail_without_overwriting_previous_output() {
    let temp = std::env::temp_dir().join(format!("igata-robust-{}", std::process::id()));
    fs::create_dir(&temp).unwrap();
    let input = temp.join("input.wasm");
    let out = temp.join("output");
    let valid = wat::parse_str("(module (func (export \"x\") (result i32) i32.const 1))").unwrap();
    fs::write(&input, &valid).unwrap();
    igata::compile(&input, &out).unwrap();
    let generated = fs::read(out.join("src/lib.rs")).unwrap();
    let mut state = 0x9e3779b97f4a7c15;
    for case in 0..256 {
        let mut data = valid.clone();
        match case % 4 {
            0 => data.truncate(data.len() - 1 - (case % 3)),
            1 => data.extend_from_slice(&[0xff, random(&mut state) as u8]),
            2 => data.extend_from_slice(&[0, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80]),
            _ => {
                data[4] = 2 + (random(&mut state) % 250) as u8;
                for b in &mut data[8..] {
                    *b = random(&mut state) as u8;
                }
            }
        }
        fs::write(&input, data).unwrap();
        assert!(igata::compile(&input, &out).is_err(), "case {case}");
    }
    for bad in [
        "(module",
        "(module (func i32.add))",
        "(module (memory 2 1))",
        "(module (start 123))",
        r#"(module (func (export "bad") unreachable call_ref 999))"#,
        r#"(module (func (export "bad") unreachable cont.new 999))"#,
        r#"(module (table 1 funcref) (func (export "bad") unreachable call_indirect (type 999)))"#,
    ] {
        fs::write(&input, bad).unwrap();
        assert!(igata::compile(&input, &out).is_err(), "{bad}");
    }
    assert_eq!(generated, fs::read(out.join("src/lib.rs")).unwrap());
    fs::remove_dir_all(temp).unwrap();
}

#[test]
fn memory_and_table_faults_leave_prior_state_intact() {
    use igata::{Limits, Runtime};
    let limits = Limits {
        max_pages: 2,
        max_table: 4,
        ..Default::default()
    };
    let mut rt = Runtime::new(limits.clone(), 1, 2, 2, 4).unwrap();
    rt.extra.push(Runtime::new64(limits, 1, 2, 0, 0).unwrap());
    rt.memory[65535] = 42;
    rt.extra[0].memory[0] = 17;
    rt.table[1] = 9;
    rt.data.push(b"xy");
    rt.elements.push(std::borrow::Cow::Borrowed(&[2, 3]));
    let initial = rt.memory.clone();
    let adjacent = rt.extra[0].memory.clone();
    let table = rt.table.clone();
    let mem = Err(Trap::MemoryOutOfBounds);
    assert_eq!(rt.store(0x36, 65535, 0, 7), mem);
    assert_eq!(rt.store(0x37, u64::MAX, 1, 3), mem);
    assert_eq!(rt.memory_copy(65535, 0, 2), mem);
    assert_eq!(rt.copy_between(0, 1, 65535, 0, 2), mem);
    assert_eq!(rt.copy_between(1, 0, 0, 65535, 2), mem);
    assert_eq!(rt.copy_between(1, 0, 0, u64::MAX, 2), mem);
    assert_eq!(rt.memory_init(0, 65535, 0, 2), mem);
    assert_eq!(rt.memory_fill(65535, 0, 2), mem);
    assert_eq!(rt.memory_fill(65536, 0, 0), Ok(()));
    assert_eq!(rt.grow_at(0, 1), u32::MAX as u64);
    assert_eq!(rt.grow_at(1, 1), u64::MAX);
    assert_eq!(rt.memory, initial);
    assert_eq!(rt.extra[0].memory, adjacent);
    let bounds = Err(Trap::TableOutOfBounds);
    assert_eq!(rt.table_init(0, 1, 0, 2), bounds);
    assert_eq!(rt.table_copy(1, 0, 2), bounds);
    assert_eq!(rt.table_fill(1, 0, u64::MAX), bounds);
    assert_eq!(rt.table, table);
}

#[test]
fn unsupported_imports_stay_lazy_and_preview1_checks_widths() {
    const P1: &str = "wasi_snapshot_preview1";
    let mut wasi = Wasi::default();
    let mut memory = [0; 32];
    let params = ["i32"; 4];
    assert!(
        wasi.validate_import(P1, "fd_write", &params, &["i32"])
            .is_ok()
    );
    assert_eq!(
        wasi.validate_import(P1, "fd_write", &params, &[]),
        Err(Trap::InvalidArguments)
    );
    assert_eq!(
        wasi.validate_import(P1, "fd_write", &["i64"; 4], &["i32"]),
        Err(Trap::InvalidArguments)
    );
    assert_eq!(
        wasi.validate_import(P1, "fd_seek", &params, &["i32"]),
        Err(Trap::InvalidArguments)
    );
    assert!(
        wasi.validate_import(P1, "fd_seek", &["i32", "i64", "i32", "i32"], &["i32"])
            .is_ok()
    );
    assert_eq!(
        wasi.validate_import(P1, "proc_exit", &["i32"], &["i32"]),
        Err(Trap::InvalidArguments)
    );
    assert!(
        wasi.validate_import(P1, "future_extension", &[], &[])
            .is_ok()
    );
    assert!(wasi.validate_import("custom", "fd_write", &[], &[]).is_ok());
    assert_eq!(
        wasi.call("custom", "fd_write", &[], &mut memory),
        Err(Trap::UnknownImport)
    );
    assert_eq!(
        wasi.call(P1, "future_extension", &[], &mut memory),
        Ok(vec![52])
    );
    assert_eq!(
        wasi.call(P1, "sock_accept", &[0, 0, 0], &mut memory),
        Ok(vec![76])
    );
    assert!(wasi.stdout().is_empty());
    assert_eq!(memory, [0; 32]);
}
