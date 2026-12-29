use igata::{Options, compile, generate};
use std::{fs, path::PathBuf, time::SystemTime};

struct Fixture(PathBuf);
impl Fixture {
    fn new(label: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("igata-output-{label}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let f = Self(root.canonicalize().unwrap());
        f.write("(module (func (export \"x\") (result i32) i32.const 7))");
        f
    }
    fn input(&self) -> PathBuf {
        self.0.join("input.wat")
    }
    fn out(&self) -> PathBuf {
        self.0.join("guest")
    }
    fn write(&self, source: &str) {
        fs::write(self.input(), source).unwrap();
    }
    fn compile(&self) -> Result<(), String> {
        compile(&self.input(), &self.out())
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn regeneration_preserves_unchanged_files_and_unrelated_content() {
    let f = Fixture::new("regenerate");
    f.compile().unwrap();
    let unchanged = f.out().join("src/runtime.rs");
    fs::File::options()
        .write(true)
        .open(&unchanged)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH)
        .unwrap();
    let before = fs::metadata(&unchanged).unwrap().modified().unwrap();
    let custom = f.out().join("src/main.rs");
    fs::write(&custom, "fn main() {}").unwrap();
    let part = f.out().join("src/part0.rs");
    let previous = f.0.join("previous");
    fs::hard_link(&part, &previous).unwrap();
    f.write("(module (func (export \"different\") (result i32) i32.const 9))");
    f.compile().unwrap();
    assert_eq!(
        before,
        fs::metadata(&unchanged).unwrap().modified().unwrap()
    );
    assert_eq!(fs::read_to_string(custom).unwrap(), "fn main() {}");
    assert_ne!(fs::read(part).unwrap(), fs::read(previous).unwrap());
    assert!(!f.out().join(".igata-writing").exists());
}

#[test]
fn late_validation_failure_preserves_each_preexisting_file() {
    let f = Fixture::new("validation");
    f.compile().unwrap();
    let part = f.out().join("src/part0.rs");
    let initial = fs::read(&part).unwrap();
    let prefix = format!(
        "(module (func (export \"replacement\") (result i32) i32.const 9) {}",
        "(func)".repeat(32)
    );
    let mut options = Options {
        jobs: 1,
        split: 1,
        ..Default::default()
    };
    f.write(&format!("{prefix} (func i32.add))"));
    assert!(generate(&f.input(), &f.out(), &options).is_err());
    assert_eq!(fs::read(&part).unwrap(), initial);
    assert!(!f.out().join("src/part1.rs").exists());
    assert!(!f.out().join(".igata-writing").exists());

    options.profile = "unknown".into();
    f.write(&format!("{prefix})"));
    assert!(generate(&f.input(), &f.out(), &options).is_err());
    assert_eq!(fs::read(part).unwrap(), initial);
    assert!(!f.out().join(".igata-writing").exists());
}

#[test]
fn unrelated_marker_and_competing_writer_are_preserved() {
    let f = Fixture::new("marker");
    fs::create_dir(f.out()).unwrap();
    let marker = f.out().join(".igata-generated");
    fs::write(&marker, "unexpected").unwrap();
    assert!(f.compile().is_err());
    assert_eq!(fs::read_to_string(&marker).unwrap(), "unexpected");
    fs::write(&marker, "1\n").unwrap();
    let stage = f.out().join(".igata-writing");
    fs::create_dir(&stage).unwrap();
    fs::write(stage.join("sentinel"), "reserved").unwrap();
    assert!(f.compile().is_err());
    assert_eq!(
        fs::read_to_string(stage.join("sentinel")).unwrap(),
        "reserved"
    );
}

#[cfg(unix)]
#[test]
fn symlinks_in_destinations_and_marker_are_rejected() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new("links");
    let real = f.0.join("real");
    fs::create_dir(&real).unwrap();
    symlink(&real, f.out()).unwrap();
    assert!(f.compile().is_err());
    assert!(fs::read_dir(&real).unwrap().next().is_none());
    fs::remove_file(f.out()).unwrap();
    fs::create_dir(f.out()).unwrap();
    let marker = f.out().join(".igata-generated");
    let sentinel = real.join("sentinel");
    fs::write(&sentinel, "1\n").unwrap();
    symlink(&sentinel, &marker).unwrap();
    assert!(f.compile().is_err());
    fs::remove_file(&marker).unwrap();
    fs::write(&marker, "1\n").unwrap();
    let src = f.out().join("src");
    symlink(&real, &src).unwrap();
    assert!(f.compile().is_err());
    fs::remove_file(&src).unwrap();
    f.compile().unwrap();
    let manifest = f.out().join("Cargo.toml");
    fs::remove_file(&manifest).unwrap();
    symlink(&sentinel, &manifest).unwrap();
    let part = src.join("part0.rs");
    let old = fs::read(&part).unwrap();
    f.write("(module (func (export \"y\") (result i32) i32.const 14))");
    assert!(f.compile().is_err());
    assert_eq!(fs::read(part).unwrap(), old);
    assert_eq!(fs::read_to_string(sentinel).unwrap(), "1\n");
}
