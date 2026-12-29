//! End-to-end recipe tests use the same public CLI as an external user.
use std::{fs, path::PathBuf, process::Command};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Fixture {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("igata-recipe-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn run(&self, args: &[&str], success: bool) {
        let result = Command::new(env!("CARGO_BIN_EXE_igata"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(
            result.status.success(),
            success,
            "{args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    fn put(&self, name: &str, content: &str) {
        fs::write(self.0.join(name), content).unwrap();
    }
    fn get(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap()
    }
}

#[test]
fn init_preserves_user_files_and_checks_source_policy() {
    let f = Fixture::new("init");
    f.run(&["init"], true);
    f.put("guest.c", "keep this file");
    f.run(&["init"], false);
    assert_eq!(f.get("guest.c"), "keep this file");
    let base = f.get("igata.toml");
    for bad in [
        "[source]\ngit = 'https://example.invalid/repo'\nrev = 'main'",
        "[source]\nsha256 = { 'guest.c' = '0000' }",
        "[source]\nsha256 = { '../guest.c' = '0000' }",
        "[source]\nsha256 = { '/guest.c' = '0000' }",
        "[unrecognized]\nfield = true",
    ] {
        f.put("igata.toml", &format!("{base}\n{bad}\n"));
        f.run(&["fetch"], false);
    }
}

#[test]
fn lock_regeneration_api_and_provenance() {
    let f = Fixture::new("lock");
    f.put("igata.toml", include_str!("../recipes/wat/igata.toml"));
    f.put("gcd.wat", include_str!("../recipes/wat/gcd.wat"));
    f.put("smoke.rs", include_str!("../recipes/wat/smoke.rs"));
    f.run(&["build", "--locked"], false);
    f.run(&["build"], true);
    let lock = f.get("igata.lock");
    assert!(!lock.contains(&*f.0.to_string_lossy()));
    f.run(&["build", "--locked"], true);
    f.run(&["generate"], true);
    assert_eq!(f.get("target/igata/igata-gcd/crate/igata.lock"), lock);
    let sbom = f.get("target/igata/igata-gcd/crate/bom.cdx.json");
    assert!(sbom.contains("SHA-256"));
    assert!(!sbom.contains(&*f.0.to_string_lossy()));
    f.put("api.json", "{}");
    f.run(&["api-diff"], true);
    f.put("api.json", r#"{"FunctionDecl:removed":{}}"#);
    f.run(&["api-diff"], false);
    f.put("target/igata/igata-gcd/guest.wasm", "tampered");
    f.run(&["generate"], false);
    f.put("gcd.wat", "(module)");
    f.run(&["build", "--locked"], false);
    assert_eq!(f.get("igata.lock"), lock);
}
