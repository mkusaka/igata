use std::{fs, process::Command};

#[test]
fn repeated_branch_targets_keep_dispatch_in_a_small_generated_body() {
    let root = std::env::temp_dir().join(format!("igata-wide-br-table-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let input = root.join("routes.wat");
    let out = root.join("guest");
    let near = "$near ".repeat(1024);
    let middle = "$middle ".repeat(1024);
    fs::write(
        &input,
        format!(
            r#"(module
            (func (export "route") (param i32) (result i32)
                block $exit (result i32)
                    block $middle (result i32)
                        block $singleton (result i32)
                            block $near (result i32)
                                i32.const 11 local.get 0
                                br_table {near}$singleton {middle}$exit $exit $exit $near $near $exit
                            end
                            drop i32.const 22 br $exit
                        end
                        drop i32.const 44 br $exit
                    end
                    drop i32.const 33
                end)
            (func (export "default_only") (param i32) (result i32)
                block $done (result i32)
                    i32.const 55 i32.const 12 local.get 0 i32.div_u
                    br_table $done $done $done
                end))"#
        ),
    )
    .unwrap();
    igata::compile(&input, &out).unwrap();

    // Expanding each of the 2,054 explicit targets to a Rust arm would
    // exceed this cap even without any code for branch arguments.
    let source = fs::read_to_string(out.join("src/part0.rs")).unwrap();
    assert!(source.len() < 16_384, "{} Rust body bytes", source.len());
    let default_only = source.split_once("pub fn f1(").unwrap().1;
    assert!(!default_only.contains("match x["));

    fs::write(
        out.join("src/main.rs"),
        r#"
        use igata_guest::{Instance, Limits, Trap};

        fn main() {
            let mut guest = Instance::new((), Limits::default()).unwrap();
            for (selector, result) in [
                (0, 22),
                (1023, 22),
                (1024, 44),
                (1025, 33),
                (2048, 33),
                (2049, 11),
                (2051, 11),
                (2052, 22),
                (2053, 22),
                (2054, 11),
                (i32::MIN, 11),
                (-1, 11),
            ] {
                assert_eq!(guest.export_route(selector), Ok(result));
            }
            for divisor in [1, 6, 12, -1] {
                assert_eq!(guest.export_default_only(divisor), Ok(55));
            }
            assert_eq!(guest.export_default_only(0), Err(Trap::IntegerDivisionByZero));
        }
        "#,
    )
    .unwrap();
    let status = Command::new(env!("CARGO"))
        .args(["run", "--offline", "--quiet", "-j1", "--manifest-path"])
        .arg(out.join("Cargo.toml"))
        .status()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(status.success());
}
