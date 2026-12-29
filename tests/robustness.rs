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
    ] {
        fs::write(&input, bad).unwrap();
        assert!(igata::compile(&input, &out).is_err(), "{bad}");
    }
    assert_eq!(generated, fs::read(out.join("src/lib.rs")).unwrap());
    fs::remove_dir_all(temp).unwrap();
}
