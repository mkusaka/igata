use std::{fs, path::Path, process::Command};

#[test]
fn shared_guest_agents() {
    let dir = std::env::temp_dir().join(format!("igata-threads-{}", std::process::id()));
    igata::generate(
        Path::new("tests/guests/threads.wat"),
        &dir,
        &igata::Options {
            split_crates: 3,
            ..Default::default()
        },
    )
    .unwrap();
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(
        dir.join("tests/shared.rs"),
        include_str!("fixtures/threads.in"),
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["test", "--quiet", "-j1", "--offline", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .args(["--test", "shared"])
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn all_integer_atomic_widths_match_v8() {
    use std::fmt::Write;
    let mut wat = String::from("(module (memory (export \"memory\") 1 1 shared)\n");
    for op in 0x10..=0x4e {
        let family = (op - 0x10) / 7;
        let (ty, narrow) = [
            ("i32", ""),
            ("i64", ""),
            ("i32", "8"),
            ("i32", "16"),
            ("i64", "8"),
            ("i64", "16"),
            ("i64", "32"),
        ][(op - 0x10) % 7];
        let suffix = if narrow.is_empty() { "" } else { "_u" };
        write!(
            wat,
            "(func (export \"{op}\") (param i64 i64) (result i64) i32.const 0 "
        )
        .unwrap();
        let argc = match family {
            0 => 0,
            8 => 2,
            _ => 1,
        };
        for arg in 0..argc {
            write!(wat, "local.get {arg} ").unwrap();
            if ty == "i32" {
                wat.push_str("i32.wrap_i64 ");
            }
        }
        let name = match family {
            0 => format!("load{narrow}{suffix}"),
            1 => format!("store{narrow}"),
            _ => format!(
                "rmw{narrow}.{}{suffix}",
                ["add", "sub", "and", "or", "xor", "xchg", "cmpxchg"][family - 2]
            ),
        };
        write!(wat, "{ty}.atomic.{name} offset=8 ").unwrap();
        if family == 1 {
            wat.push_str("i64.const 0")
        } else if ty == "i32" {
            wat.push_str("i64.extend_i32_u")
        }
        wat.push_str(")\n");
    }
    wat.push(')');
    let dir = std::env::temp_dir().join(format!("igata-atomic-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("atomics.wasm");
    fs::write(&input, wat::parse_str(&wat).unwrap()).unwrap();
    let out = Command::new("node")
        .arg("tests/fixtures/atomics.cjs")
        .arg(&input)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let project = dir.join("guest");
    igata::compile(&input, &project).unwrap();
    fs::write(project.join("src/cases"), out.stdout).unwrap();
    fs::write(
        project.join("src/main.rs"),
        r#"
        fn main(){
            let mut vm=igata_guest::Instance::new((),Default::default()).unwrap();
            let mut count=0;
            for row in include_str!("cases").lines() {
                let mut cols=row.split_ascii_whitespace();
                let op=cols.next().unwrap();
                let mut next=||cols.next().unwrap().parse::<u64>().unwrap();
                let (old,a,b,ret,after)=(next(),next(),next(),next(),next());
                vm.rt.store(0x37,8,0,old).unwrap();
                assert_eq!(vm.invoke(op,&[a,b]).unwrap(),[ret],"{row}");
                assert_eq!(vm.rt.load(0x29,8,0).unwrap(),after,"{row}");
                count+=1;
            }
            assert_eq!(count,4032);
        }"#,
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--quiet", "--offline", "-j1", "--manifest-path"])
            .arg(project.join("Cargo.toml"))
            .status()
            .unwrap()
            .success()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn checked_thread_spawn_abi() {
    let dir = std::env::temp_dir().join(format!("igata-spawn-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let wat = dir.join("abi.wat");
    for (arg, tid, valid) in [
        ("i64", "i32", false),
        ("i32", "f32", false),
        ("i32", "i32", true),
    ] {
        fs::write(
            &wat,
            format!(
                r#"(module
            (import "wasi" "thread-spawn" (func (param {arg}) (result i32)))
            (memory 1 1 shared)
            (func (export "wasi_thread_start") (param {tid} i32)))"#
            ),
        )
        .unwrap();
        igata::compile(&wat, &dir.join("guest")).unwrap();
        let source = fs::read_to_string(dir.join("guest/src/lib.rs")).unwrap();
        assert!(source.contains(&format!("const VALID_THREAD_ABI:bool={valid};")));
    }
    fs::remove_dir_all(dir).unwrap();
}
