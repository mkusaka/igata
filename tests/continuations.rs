use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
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
fn continuation_handlers() {
    check("continuations", include_str!("fixtures/continuations.in"));
}
#[test]
fn aggregate_stack_limits() {
    check(
        "continuation_limits",
        include_str!("fixtures/continuation_limits.in"),
    );
}
fn check(name: &str, driver: &str) {
    let tmp = Temp::new(name);
    let dir = &tmp.0;
    igata::compile(&Path::new("tests/guests").join(format!("{name}.wat")), dir).unwrap();
    fs::write(dir.join("src/main.rs"), driver).unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .env("CARGO_PROFILE_DEV_PANIC", "abort")
            .status()
            .unwrap()
            .success()
    );
}
