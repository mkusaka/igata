use std::{fs, path::PathBuf, process::Command};
struct Temp(PathBuf);
impl Temp {
    fn new(label: &str) -> Self {
        let p = std::env::temp_dir().join(format!("igata-{label}-{}", std::process::id()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn private_recursive_dependencies_keep_local_indices() {
    let root = Temp::new("type-private");
    let mut opts = igata::Options::default();
    opts.type_providers.insert(
        "p".into(),
        r#"(module
      (rec (type $root (struct (field (ref null $list))))
           (type $list (array (ref null $edge)))
           (type $edge (struct (field (ref null $root)))))
      (type $unused (array i32))
      (export "r" (type $root)))"#
            .into(),
    );
    for binary in [false, true] {
        let path = root.0.join("in.wasm");
        if binary {
            // Import #0 references two private types. The local structure
            // and function type are #1 and #2 in the original module.
            let mut bytes = b"\0asm\x01\0\0\0".to_vec();
            for (id, part) in [
                (2, &[1, 1, b'p', 1, b'r', 5, 0, 0x6b][..]),
                (1, &[2, 0x5f, 2, 0x7f, 0, 0x7f, 0, 0x60, 0, 1, 0x7f]),
                (3, &[1, 2]),
                (7, &[1, 3, b'r', b'u', b'n', 0, 0]),
                (
                    10,
                    &[
                        1, 22, 0, 0xfb, 1, 0, 0xfb, 2, 0, 0, 0xd1, 0x41, 0, 0x41, 41, 0xfb, 0, 1,
                        0xfb, 2, 1, 1, 0x6a, 0xb,
                    ],
                ),
            ] {
                bytes.extend([id, part.len() as u8]);
                bytes.extend(part);
            }
            opts.binary_draft = "type-imports".into();
            fs::write(&path, bytes).unwrap();
        } else {
            fs::write(
                &path,
                r#"(module (import "p" "r" (type $r (sub struct)))
              (type $list (struct (field i32) (field i32)))
              (type $fn (func (result i32)))
              (func (export "run") (type 2)
                struct.new_default 0 struct.get 0 0 ref.is_null
                i32.const 0 i32.const 41 struct.new 1 struct.get 1 1 i32.add))"#,
            )
            .unwrap();
        }
        let out = root.0.join(if binary { "bin" } else { "text" });
        igata::generate(&path, &out, &opts).unwrap();
        fs::write(out.join("src/main.rs"),"use igata_guest::{Instance,Limits};fn main(){let mut m=Instance::new((),Limits::default()).unwrap();assert_eq!(m.export_run(),Ok(42));}").unwrap();
        assert!(
            Command::new(env!("CARGO"))
                .args(["run", "--offline", "--quiet", "-j1"])
                .current_dir(out)
                .status()
                .unwrap()
                .success()
        );
    }
}
