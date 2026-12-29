//! An external oracle keeps process-wide rounding control out of Rust code.
#[cfg(target_os = "linux")]
#[test]
fn hardware_rounding_modes() {
    use std::{fs, process::Command};
    let dir = std::env::temp_dir().join(format!("igata-rounding-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let bin = dir.join("reference");
    assert!(
        Command::new("cc")
            .args([
                "-std=c11",
                "-O0",
                "-frounding-math",
                "-ffp-contract=off",
                "tests/fixtures/rounding.c",
                "-lm",
                "-o"
            ])
            .arg(&bin)
            .status()
            .unwrap()
            .success()
    );
    let report = Command::new(&bin).output().unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(report.status.success());
    assert_eq!(report.stdout.len(), 60 * 8192 * 24);
    for (i, record) in report.stdout.as_chunks::<24>().0.iter().enumerate() {
        let [a, b, expected] = std::array::from_fn(|n| {
            u64::from_ne_bytes(record[n * 8..n * 8 + 8].try_into().unwrap())
        });
        let op = (i / 8192) as u32;
        let actual = igata::rounding::eval(128 + op, a, b);
        let nan = |x: u64| {
            if matches!(op%20,0..=4|10..=14) {
                f32::from_bits(x as u32).is_nan()
            } else {
                f64::from_bits(x).is_nan()
            }
        };
        if nan(actual) && nan(expected) {
            continue;
        }
        assert_eq!(actual, expected, "op {op}, x={a:x}, y={b:x}");
    }
}
