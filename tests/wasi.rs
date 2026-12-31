#![forbid(unsafe_code)]

#[path = "../src/gc.rs"]
pub mod gc;
#[path = "../src/runtime.rs"]
#[allow(dead_code)]
mod runtime;
use runtime::{Host, Trap};
#[path = "../src/wasi.rs"]
mod wasi;
use wasi::Wasi;

const P1: &str = "wasi_snapshot_preview1";

fn call(w: &mut Wasi, name: &str, a: &[u64], mem: &mut [u8]) -> u64 {
    w.call(P1, name, a, mem).unwrap()[0]
}
fn u32_at(m: &[u8], p: usize) -> u32 {
    u32::from_le_bytes(m[p..p + 4].try_into().unwrap())
}
fn iov(m: &mut [u8], p: usize, addr: u32, n: u32) {
    m[p..p + 4].copy_from_slice(&addr.to_le_bytes());
    m[p + 4..p + 8].copy_from_slice(&n.to_le_bytes());
}

#[test]
fn neither_process_nor_ambient_capabilities_are_inherited() {
    let mut w = Wasi::default();
    let mut m = [255; 32];
    for (name, args, code) in [
        ("random_get", &[0, 1][..], 76),
        ("clock_time_get", &[0, 1, 0], 76),
        ("sock_send", &[0, 0, 0, 0, 0], 76),
        ("fd_prestat_get", &[3, 0], 8),
        ("environ_sizes_get", &[0, 4], 0),
        ("path_symlink", &[3, 0, 0, 0, 0], 52),
    ] {
        assert_eq!(call(&mut w, name, args, &mut m), code);
    }
    assert_eq!(&m[..8], &[0; 8]);
    assert_eq!(w.call(P1, "proc_exit", &[7], &mut m), Err(Trap::Exit(7)));
    assert_eq!(
        w.call(P1, "fd_write", &[], &mut m),
        Err(Trap::InvalidArguments)
    );
    assert_eq!(
        w.call("custom", "proc_exit", &[0], &mut m),
        Err(Trap::UnknownImport)
    );
}

#[test]
fn standard_unsupported_imports_validate_abi_without_host_effects() {
    let mut w = Wasi::default()
        .stdin(vec![17, 29])
        .output_limit(8)
        .mount_readonly("fixture", vec![11, 22])
        .unwrap();
    let mut memory = [0x5a; 64];
    for (name, params) in [
        ("fd_renumber", &["i32", "i32"][..]),
        ("fd_filestat_set_times", &["i32", "i64", "i64", "i32"][..]),
        (
            "path_filestat_set_times",
            &["i32", "i32", "i32", "i32", "i64", "i64", "i32"][..],
        ),
        (
            "path_link",
            &["i32", "i32", "i32", "i32", "i32", "i32", "i32"][..],
        ),
        (
            "path_readlink",
            &["i32", "i32", "i32", "i32", "i32", "i32"][..],
        ),
        ("path_symlink", &["i32", "i32", "i32", "i32", "i32"][..]),
    ] {
        assert_eq!(w.validate_import(P1, name, params, &["i32"]), Ok(()));
        assert_eq!(
            w.validate_import(P1, name, &params[..params.len() - 1], &["i32"]),
            Err(Trap::InvalidArguments)
        );
        let mut wrong = params.to_vec();
        wrong[0] = "i64";
        assert_eq!(
            w.validate_import(P1, name, &wrong, &["i32"]),
            Err(Trap::InvalidArguments)
        );
        assert_eq!(
            w.validate_import(P1, name, params, &["i64"]),
            Err(Trap::InvalidArguments)
        );
        let args = vec![u64::MAX; params.len()];
        assert_eq!(call(&mut w, name, &args, &mut memory), 52);
        assert_eq!(
            w.call(P1, name, &args[..args.len() - 1], &mut memory),
            Err(Trap::InvalidArguments)
        );
        assert_eq!(memory, [0x5a; 64]);
        assert_eq!(w.file("fixture"), Some(&[11, 22][..]));
        assert!(w.stdout().is_empty() && w.stderr().is_empty());
    }
    iov(&mut memory, 0, 32, 2);
    assert_eq!(call(&mut w, "fd_read", &[0, 0, 1, 16], &mut memory), 0);
    assert_eq!(&memory[32..34], &[17, 29]);
}

#[test]
fn socket_imports_are_typed_and_all_capability_denied() {
    let mut w = Wasi::default().stdin(vec![17, 29]).output_limit(8);
    let mut memory = [0x5a; 64];
    for (name, arity) in [
        ("sock_accept", 3),
        ("sock_recv", 6),
        ("sock_send", 5),
        ("sock_shutdown", 2),
    ] {
        let params = vec!["i32"; arity];
        assert_eq!(w.validate_import(P1, name, &params, &["i32"]), Ok(()));
        assert_eq!(
            w.validate_import(P1, name, &params[..arity - 1], &["i32"]),
            Err(Trap::InvalidArguments)
        );
        let mut wrong = params.clone();
        wrong[0] = "i64";
        assert_eq!(
            w.validate_import(P1, name, &wrong, &["i32"]),
            Err(Trap::InvalidArguments)
        );
        assert_eq!(
            w.validate_import(P1, name, &params, &[]),
            Err(Trap::InvalidArguments)
        );
        let args = vec![0; arity];
        assert_eq!(call(&mut w, name, &args, &mut memory), 76);
        assert_eq!(
            w.call(P1, name, &args[..arity - 1], &mut memory),
            Err(Trap::InvalidArguments)
        );
        assert_eq!(memory, [0x5a; 64]);
        assert!(w.stdout().is_empty());
        assert!(w.stderr().is_empty());
    }
    // The denied calls did not consume or alter the explicit stdin.
    iov(&mut memory, 0, 32, 2);
    assert_eq!(call(&mut w, "fd_read", &[0, 0, 1, 16], &mut memory), 0);
    assert_eq!(&memory[32..34], &[17, 29]);
}

#[test]
fn arguments_and_environment_are_packed_as_nul_terminated_vectors() {
    let mut w = Wasi::builder().arg("test").arg("x").env("k", "abc").build();
    let mut m = [255; 32];
    assert_eq!(call(&mut w, "args_sizes_get", &[0, 4], &mut m), 0);
    assert_eq!((u32_at(&m, 0), u32_at(&m, 4)), (2, 7));
    assert_eq!(call(&mut w, "args_get", &[0, 8], &mut m), 0);
    assert_eq!((u32_at(&m, 0), u32_at(&m, 4)), (8, 13));
    assert_eq!(&m[8..15], b"test\0x\0");
    assert_eq!(call(&mut w, "environ_get", &[4, 12], &mut m), 0);
    assert_eq!(&m[12..18], b"k=abc\0");
    assert_eq!(call(&mut w, "args_get", &[0, 26], &mut m), 21);
}

#[test]
fn injected_clock_and_entropy_are_deterministic() {
    let mut w = Wasi::default()
        .clock(|id| (id == 1).then_some(42))
        .random(|b| {
            b.fill(9);
            true
        });
    let mut m = [0; 16];
    assert_eq!(call(&mut w, "clock_time_get", &[1, 0, 0], &mut m), 0);
    assert_eq!(call(&mut w, "clock_time_get", &[0, 0, 0], &mut m), 76);
    assert_eq!(call(&mut w, "random_get", &[8, 8], &mut m), 0);
    assert_eq!(m[0], 42);
    assert_eq!(&m[8..], &[9; 8]);
}

#[test]
fn sparse_iovecs_stdin_eof_and_shared_capture_limit() {
    let mut w = Wasi::default().stdin(b"abcd".to_vec()).output_limit(6);
    let mut m = [0; 64];
    iov(&mut m, 0, 32, 2);
    iov(&mut m, 8, 42, 3);
    assert_eq!(call(&mut w, "fd_read", &[0, 0, 2, 24], &mut m), 0);
    assert_eq!(u32_at(&m, 24), 4);
    assert_eq!(&m[32..34], b"ab");
    assert_eq!(&m[42..44], b"cd");
    assert_eq!(call(&mut w, "fd_read", &[0, 0, 2, 24], &mut m), 0);
    assert_eq!(u32_at(&m, 24), 0);
    assert_eq!(call(&mut w, "fd_write", &[2, 0, 1, 24], &mut m), 0);
    assert_eq!(call(&mut w, "fd_write", &[1, 0, 2, 24], &mut m), 51);
    assert_eq!(call(&mut w, "fd_write", &[1, 8, 1, 24], &mut m), 0);
    assert_eq!(w.stdout(), b"cd\0");
    assert_eq!(w.stderr(), b"ab");
    assert_eq!(call(&mut w, "fd_close", &[1], &mut m), 0);
    assert_eq!(call(&mut w, "fd_write", &[1, 8, 1, 24], &mut m), 8);
}

#[test]
fn invalid_iovecs_do_not_partially_consume_input_or_output() {
    let mut w = Wasi::default().stdin(vec![5]);
    let mut m = [0; 64];
    iov(&mut m, 0, 32, 1);
    iov(&mut m, 8, u32::MAX, 3);
    assert_eq!(call(&mut w, "fd_read", &[0, 0, 2, 24], &mut m), 21);
    assert_eq!(call(&mut w, "fd_write", &[1, 0, 2, 24], &mut m), 21);
    assert!(w.stdout().is_empty());
    assert_eq!(call(&mut w, "fd_read", &[0, 0, 1, 63], &mut m), 21);
    assert_eq!(call(&mut w, "fd_read", &[0, 0, 1, 24], &mut m), 0);
    assert_eq!(m[32], 5);
    assert_eq!(
        call(&mut w, "fd_write", &[1, 0, u32::MAX as u64, 24], &mut m),
        28
    );
}

#[test]
fn readonly_snapshot_stays_immutable_even_with_writable_scratch() {
    let mut w = Wasi::default()
        .scratch(80)
        .mount_readonly("x", vec![7, 8])
        .unwrap();
    let mut m = [0; 64];
    m[0] = b'x';
    assert_eq!(
        call(&mut w, "path_open", &[3, 0, 0, 1, 0, 64, 0, 0, 4], &mut m),
        76
    );
    assert_eq!(
        call(&mut w, "path_open", &[3, 0, 0, 1, 8, 2, 0, 0, 4], &mut m),
        76
    );
    assert_eq!(call(&mut w, "path_unlink_file", &[3, 0, 1], &mut m), 76);
    assert_eq!(
        call(&mut w, "path_open", &[3, 0, 0, 1, 0, 2, 0, 0, 4], &mut m),
        0
    );
    assert_eq!(u32_at(&m, 4), 4);
    iov(&mut m, 8, 32, 8);
    assert_eq!(call(&mut w, "fd_read", &[4, 8, 1, 24], &mut m), 0);
    assert_eq!(&m[32..34], &[7, 8]);
    assert_eq!(call(&mut w, "fd_write", &[4, 8, 1, 24], &mut m), 76);
    assert_eq!(w.file("x"), Some(&[7, 8][..]));
}

#[test]
fn path_traversal_and_invalid_names_are_rejected() {
    let mut w = Wasi::default().scratch(4096);
    let mut m = [0; 64];
    for name in ["..", "../x", "a/../x", "/x", "x\\y", "x\0", "././../x"] {
        m[..name.len()].copy_from_slice(name.as_bytes());
        assert_eq!(
            call(
                &mut w,
                "path_open",
                &[3, 0, 0, name.len() as u64, 1, 64, 0, 0, 32],
                &mut m
            ),
            76
        );
    }
}

#[test]
fn virtual_file_seek_resize_quota_and_rights_attenuation() {
    let mut w = Wasi::default().scratch(8);
    let mut m = [0; 64];
    m[0] = b'x';
    let rights = 2 | 4 | 32 | 64 | (1 << 22);
    assert_eq!(
        call(
            &mut w,
            "path_open",
            &[3, 0, 0, 1, 1, rights, 0, 0, 4],
            &mut m
        ),
        0
    );
    iov(&mut m, 8, 32, 3);
    m[32..35].copy_from_slice(b"abc");
    assert_eq!(call(&mut w, "fd_pwrite", &[4, 8, 1, 2, 24], &mut m), 0);
    assert_eq!(call(&mut w, "fd_tell", &[4, 24], &mut m), 0);
    assert_eq!(u32_at(&m, 24), 0);
    assert_eq!(w.file("x"), Some(&b"\0\0abc"[..]));
    assert_eq!(
        call(&mut w, "fd_seek", &[4, (-2i64) as u64, 2, 24], &mut m),
        0
    );
    assert_eq!(u32_at(&m, 24), 3);
    assert_eq!(call(&mut w, "fd_write", &[4, 8, 1, 24], &mut m), 0);
    assert_eq!(w.file("x"), Some(&b"\0\0aabc"[..]));
    assert_eq!(call(&mut w, "fd_write", &[4, 8, 1, 24], &mut m), 51);
    assert_eq!(call(&mut w, "fd_filestat_set_size", &[4, 4], &mut m), 0);
    assert_eq!(call(&mut w, "fd_fdstat_set_rights", &[4, 2, 0], &mut m), 0);
    assert_eq!(
        call(&mut w, "fd_fdstat_set_rights", &[4, rights, 0], &mut m),
        76
    );
    assert_eq!(call(&mut w, "fd_write", &[4, 8, 1, 24], &mut m), 76);
    assert_eq!(call(&mut w, "fd_close", &[4], &mut m), 0);
    assert_eq!(call(&mut w, "path_unlink_file", &[3, 0, 1], &mut m), 0);
    assert!(w.file("x").is_none());
}

#[test]
fn empty_directory_mounts_use_the_virtual_namespace() {
    let mut w = Wasi::default().mount_directory("d/empty").unwrap();
    let mut mem = [0; 128];
    mem[..7].copy_from_slice(b"d/empty");
    assert_eq!(
        call(
            &mut w,
            "path_open",
            &[3, 0, 0, 7, 2, 1 << 14, 0, 0, 8],
            &mut mem
        ),
        0
    );
    assert_eq!(call(&mut w, "fd_readdir", &[4, 32, 64, 0, 12], &mut mem), 0);
    assert_eq!(u32_at(&mem, 12), 0);
    assert_eq!(w.clone().mount_readonly("d/empty", vec![]).err(), Some(20));
    assert_eq!(w.clone().mount_directory("d").err(), Some(20));
    assert_eq!(w.mount_directory("../escape").err(), Some(76));
}

#[test]
fn directory_handles_are_scoped_and_listing_supports_resume() {
    let mut w = Wasi::default()
        .scratch(128)
        .mount_readonly("d/a", vec![7])
        .unwrap();
    let mut mem = [0u8; 256];
    mem[..4].copy_from_slice(b"dxyz");
    let dir_rights = (1 << 13) | (1 << 14) | (1 << 10) | (1 << 26);
    assert_eq!(
        call(
            &mut w,
            "path_open",
            &[3, 0, 0, 1, 2, dir_rights, 66, 0, 8],
            &mut mem
        ),
        0
    );
    assert_eq!(
        call(&mut w, "path_open", &[4, 0, 1, 3, 1, 64, 0, 0, 8], &mut mem),
        0
    );
    assert!(w.file("d/xyz").is_some());
    assert!(w.file("xyz").is_none());
    assert_eq!(call(&mut w, "fd_readdir", &[4, 32, 25, 0, 12], &mut mem), 0);
    assert_eq!(u32_at(&mem, 12), 25);
    assert_eq!(u32_at(&mem, 32), 1);
    assert_eq!(mem[52], 4);
    assert_eq!(mem[56], b'a');
    assert_eq!(call(&mut w, "fd_readdir", &[4, 32, 64, 1, 12], &mut mem), 0);
    assert_eq!(u32_at(&mem, 12), 27);
    assert_eq!(&mem[56..59], b"xyz");
    assert_eq!(call(&mut w, "fd_readdir", &[4, 32, 64, 2, 12], &mut mem), 0);
    assert_eq!(u32_at(&mem, 12), 0);
    assert_eq!(call(&mut w, "fd_readdir", &[3, 32, 64, 0, 12], &mut mem), 0);
    assert_eq!(u32_at(&mem, 12), 25);
    assert_eq!(mem[52], 3);
    mem[..4].copy_from_slice(b"../a");
    assert_eq!(
        call(&mut w, "path_open", &[4, 0, 0, 4, 0, 2, 0, 0, 8], &mut mem),
        76
    );
}

#[test]
fn cannot_regain_parent_or_stream_rights() {
    let mut w = Wasi::default().scratch(128);
    let mut mem = [0u8; 64];
    mem[0] = b'x';
    assert_eq!(
        call(&mut w, "fd_fdstat_set_rights", &[3, 1 << 13, 2], &mut mem),
        0
    );
    assert_eq!(
        call(&mut w, "fd_fdstat_set_rights", &[3, 1 << 13, 66], &mut mem),
        76
    );
    assert_eq!(
        call(&mut w, "path_open", &[3, 0, 0, 1, 1, 2, 0, 0, 4], &mut mem),
        76
    );
    assert_eq!(
        call(&mut w, "path_open", &[3, 0, 0, 1, 0, 64, 0, 0, 4], &mut mem),
        76
    );
    assert_eq!(
        call(&mut w, "fd_fdstat_set_rights", &[1, 0, 0], &mut mem),
        0
    );
    assert_eq!(call(&mut w, "fd_write", &[1, 0, 0, 4], &mut mem), 76);
    assert_eq!(
        call(&mut w, "fd_fdstat_set_rights", &[1, 64, 0], &mut mem),
        76
    );
}

#[test]
fn mkdir_rename_unlink_rmdir_keep_file_and_directory_state_consistent() {
    let mut w = Wasi::default().scratch(16);
    let mut mem = [0u8; 128];
    mem[..6].copy_from_slice(b"d/ad/b");
    assert_eq!(
        call(&mut w, "path_create_directory", &[3, 0, 1], &mut mem),
        0
    );
    assert_eq!(
        call(&mut w, "path_open", &[3, 0, 0, 3, 1, 64, 0, 0, 8], &mut mem),
        0
    );
    assert_eq!(
        call(&mut w, "path_remove_directory", &[3, 0, 1], &mut mem),
        55
    );
    assert_eq!(
        call(&mut w, "path_rename", &[3, 0, 3, 3, 3, 3], &mut mem),
        0
    );
    assert!(w.file("d/a").is_none());
    iov(&mut mem, 16, 0, 3);
    assert_eq!(call(&mut w, "fd_write", &[4, 16, 1, 12], &mut mem), 0);
    assert_eq!(w.file("d/b"), Some(&b"d/a"[..]));
    assert_eq!(call(&mut w, "fd_close", &[4], &mut mem), 0);
    assert_eq!(call(&mut w, "path_unlink_file", &[3, 3, 3], &mut mem), 0);
    assert_eq!(
        call(&mut w, "path_remove_directory", &[3, 0, 1], &mut mem),
        0
    );
}

#[test]
fn nonblocking_poll_handles_readable_streams_timers_and_aliased_buffers() {
    let mut w = Wasi::default().stdin(b"xyz".to_vec()).clock(|_| Some(42));
    let mut mem = [0u8; 256];
    mem[0] = 7;
    mem[8] = 1;
    mem[48] = 8;
    mem[72] = 42;
    mem[88] = 1;
    assert_eq!(call(&mut w, "poll_oneoff", &[0, 48, 2, 200], &mut mem), 0);
    assert_eq!(u32_at(&mem, 200), 2);
    assert_eq!(mem[48], 7);
    assert_eq!(mem[58], 1);
    assert_eq!(u32_at(&mem, 64), 3);
    assert_eq!(mem[80], 8);
    mem[8] = 0;
    mem[24] = 100;
    assert_eq!(call(&mut w, "poll_oneoff", &[0, 48, 1, 200], &mut mem), 6);
    assert_eq!(call(&mut w, "poll_oneoff", &[0, 48, 1, 255], &mut mem), 21);
    assert_eq!(call(&mut w, "poll_oneoff", &[0, 48, 0, 200], &mut mem), 28);
}

#[test]
fn invalid_output_spans_do_not_invoke_host_callbacks() {
    let mut w = Wasi::default()
        .clock(|_| panic!("unexpected clock call"))
        .random(|_| panic!("unexpected random call"));
    let mut memory = [0; 16];
    assert_eq!(call(&mut w, "clock_time_get", &[1, 0, 9], &mut memory), 21);
    assert_eq!(call(&mut w, "clock_res_get", &[1, 9], &mut memory), 21);
    assert_eq!(call(&mut w, "random_get", &[15, 2], &mut memory), 21);
    assert_eq!(memory, [0; 16]);
}

#[test]
#[ignore = "manual host checkpoint timing, run with release optimization"]
fn snapshot_large_host_timing() {
    let mut host = Wasi::default()
        .stdin(vec![42; 4 << 20])
        .scratch(8 << 20)
        .mount_readonly("data", vec![7; 4 << 20])
        .unwrap();
    let mut mem = [0; 64];
    mem[0] = b'x';
    let rights = 4 | 64 | (1 << 22);
    assert_eq!(
        call(
            &mut host,
            "path_open",
            &[3, 0, 0, 1, 1, rights, 0, 0, 4],
            &mut mem
        ),
        0
    );
    assert_eq!(
        call(&mut host, "fd_filestat_set_size", &[4, 4 << 20], &mut mem),
        0
    );
    iov(&mut mem, 8, 32, 1);
    mem[32] = 1;
    let mut clones = [0u128; 101];
    let mut writes = [0u128; 101];
    for (clone, write) in clones.iter_mut().zip(writes.iter_mut()) {
        let start = std::time::Instant::now();
        let mut copy = std::hint::black_box(&host).clone();
        *clone = start.elapsed().as_nanos();
        let start = std::time::Instant::now();
        assert_eq!(call(&mut copy, "fd_pwrite", &[4, 8, 1, 0, 24], &mut mem), 0);
        *write = start.elapsed().as_nanos();
        assert_eq!(std::hint::black_box(copy).file("x").unwrap()[0], 1);
    }
    assert_eq!(host.file("x").unwrap()[0], 0);
    clones.sort_unstable();
    writes.sort_unstable();
    println!(
        "12 MiB host, medians of 101 trials, checkpoint {} ns, first write {} ns",
        clones[50], writes[50]
    );
}

#[test]
fn checkpoints_share_buffers_and_isolate_mutations_and_cursors() {
    let mut w = Wasi::default()
        .stdin(b"1234".to_vec())
        .scratch(8)
        .mount_readonly("ro", vec![9])
        .unwrap();
    let mut m = [0; 64];
    m[0] = b'x';
    let rights = 2 | 4 | 32 | 64 | (1 << 22);
    assert_eq!(
        call(
            &mut w,
            "path_open",
            &[3, 0, 0, 1, 1, rights, 0, 0, 4],
            &mut m
        ),
        0
    );
    iov(&mut m, 8, 32, 3);
    m[32..35].copy_from_slice(b"abc");
    for fd in [1, 2, 4] {
        assert_eq!(call(&mut w, "fd_write", &[fd, 8, 1, 24], &mut m), 0);
    }
    let mut fork = w.clone();
    for name in ["x", "ro"] {
        assert!(std::ptr::eq(
            w.file(name).unwrap(),
            fork.file(name).unwrap()
        ));
    }
    assert!(std::ptr::eq(w.stdout(), fork.stdout()));
    assert!(std::ptr::eq(w.stderr(), fork.stderr()));
    assert_eq!(call(&mut fork, "fd_filestat_set_size", &[4, 8], &mut m), 51);
    assert!(std::ptr::eq(w.file("x").unwrap(), fork.file("x").unwrap()));
    iov(&mut m, 8, 32, 1);
    for branch in [&mut fork, &mut w] {
        assert_eq!(call(branch, "fd_read", &[0, 8, 1, 24], &mut m), 0);
        assert_eq!(m[32], b'1');
    }
    assert_eq!(call(&mut fork, "fd_pwrite", &[4, 8, 1, 1, 24], &mut m), 0);
    assert_eq!(fork.file("x").unwrap(), b"a1c");
    for fd in [1, 2, 4] {
        assert_eq!(call(&mut fork, "fd_write", &[fd, 8, 1, 24], &mut m), 0);
    }
    assert_eq!(fork.stdout(), b"abc1");
    assert_eq!(fork.stderr(), b"abc1");
    assert_eq!(fork.file("x").unwrap(), b"a1c1");
    assert_eq!(w.stdout(), b"abc");
    assert_eq!(w.stderr(), b"abc");
    assert_eq!(w.file("x").unwrap(), b"abc");
    assert_eq!(call(&mut w, "fd_tell", &[4, 24], &mut m), 0);
    assert_eq!(u32_at(&m, 24), 3);
    let mut truncated = w.clone();
    assert_eq!(
        call(&mut truncated, "fd_filestat_set_size", &[4, 1], &mut m),
        0
    );
    assert_eq!(truncated.file("x").unwrap(), b"a");
    let mut grown = w.clone();
    assert_eq!(call(&mut grown, "fd_filestat_set_size", &[4, 7], &mut m), 0);
    assert_eq!(grown.file("x").unwrap(), b"abc\0\0\0\0");
    assert_eq!(w.file("x").unwrap(), b"abc");
}

#[test]
fn wasi_libc_open_narrows_inherited_rights_to_the_descriptor_kind() {
    let mut w = Wasi::default()
        .mount_readonly("lib/m.py", b"pass".to_vec())
        .unwrap();
    let mut m = [0u8; 96];
    m[..8].copy_from_slice(b"lib/m.py");
    assert_eq!(call(&mut w, "fd_fdstat_get", &[3, 16], &mut m), 0);
    let inherit = u64::from_le_bytes(m[32..40].try_into().unwrap());
    let base = inherit & !1; // wasi-libc removes fd_datasync for a read-only descriptor.
    assert_eq!(
        call(
            &mut w,
            "path_open",
            &[3, 1, 0, 3, 2, base, inherit, 4, 12],
            &mut m
        ),
        0
    );
    let dir = u64::from(u32_at(&m, 12));
    assert_eq!(call(&mut w, "fd_fdstat_get", &[dir, 16], &mut m), 0);
    assert_eq!(m[16], 3);
    assert_eq!(u32_at(&m, 24) & 2, 0); // no fd_read on directories
    assert_eq!(u64::from_le_bytes(m[32..40].try_into().unwrap()), inherit);
    assert_eq!(
        call(
            &mut w,
            "path_open",
            &[dir, 1, 4, 4, 0, base, inherit, 0, 12],
            &mut m
        ),
        0
    );
    let file = u64::from(u32_at(&m, 12));
    assert_eq!(call(&mut w, "fd_fdstat_get", &[file, 16], &mut m), 0);
    assert_eq!(m[16], 4);
    assert_eq!(u32_at(&m, 24) & (1 << 13), 0); // no path_open on files
    assert_eq!(u32_at(&m, 24) & 2, 2);
    assert_eq!(u64::from_le_bytes(m[32..40].try_into().unwrap()), 0);
    assert_eq!(
        call(
            &mut w,
            "path_open",
            &[dir, 1, 4, 4, 0, base | 64, inherit, 0, 12],
            &mut m
        ),
        76
    );
    assert_eq!(
        call(
            &mut w,
            "path_open",
            &[3, 1, 0, 3, 2, base, inherit | 64, 0, 12],
            &mut m
        ),
        76
    );
}
