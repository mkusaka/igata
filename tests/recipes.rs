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
            // Keep nested Cargo package verification inside this fixture.
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("CARGO_BUILD_TARGET_DIR")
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
    assert_eq!(lock, include_str!("../recipes/wat/igata.lock"));
    assert!(!lock.contains(&*f.0.to_string_lossy()));
    f.put("target/igata/igata-gcd/crate/src/obsolete.rs", "// old");
    f.run(&["build", "--locked"], true);
    f.run(&["generate"], true);
    assert_eq!(f.get("target/igata/igata-gcd/crate/igata.lock"), lock);
    let manifest = f.get("target/igata/igata-gcd/crate/Cargo.toml");
    assert!(manifest.contains("autotests = false"));
    assert!(manifest.contains("build = false"));
    assert!(manifest.contains("tests/recipe_0.rs"));
    assert!(manifest.contains("/src/lib.rs"));
    assert!(manifest.contains("/src/part0.rs"));
    assert!(!manifest.contains("obsolete.rs"));
    assert!(!manifest.contains("src/**"));
    let sbom = f.get("target/igata/igata-gcd/crate/bom.cdx.json");
    assert!(sbom.contains("SHA-256"));
    assert!(!sbom.contains(&*f.0.to_string_lossy()));
    f.put("api.json", "{}");
    f.run(&["api-diff"], true);
    f.put("api.json", r#"{"FunctionDecl:removed":{}}"#);
    f.run(&["api-diff"], false);
    f.put("smoke.rs", "// changed test");
    f.run(&["build", "--locked"], false);
    f.put("smoke.rs", include_str!("../recipes/wat/smoke.rs"));
    f.put("target/igata/igata-gcd/guest.wasm", "tampered");
    f.run(&["generate"], false);
    f.put("gcd.wat", "(module)");
    f.run(&["build", "--locked"], false);
    assert_eq!(f.get("igata.lock"), lock);
}

#[test]
fn selective_codegen_and_renamed_package() {
    let f = Fixture::new("codegen");
    f.put(
        "igata.toml",
        r#"
[package]
name="igata-select"
version="0.5.0"
license="MIT"
[build]
system="wat"
artifact="guest.wat"
[codegen]
entry=["selected"]
profile="size"
split=1
jobs=2
"#,
    );
    f.put(
        "guest.wat",
        r#"(module (func (export "selected")) (func (export "extra")))"#,
    );
    f.run(&["build"], true);
    let lib = f.get("target/igata/igata-select/crate/src/lib.rs");
    assert!(lib.contains("export_selected"));
    assert!(!lib.contains("export_extra"));
    let manifest = f.get("target/igata/igata-select/crate/Cargo.toml");
    assert!(manifest.contains("igata-select") && manifest.contains("0.5.0"));
    assert!(manifest.contains("opt-level = \"z\""));
    let manifest: toml::Table = toml::from_str(&manifest).unwrap();
    assert!(manifest["package"].get("description").is_none());
}

#[cfg(unix)]
#[test]
fn recipe_refuses_linked_artifacts() {
    let f = Fixture::new("links");
    f.put("igata.toml", include_str!("../recipes/wat/igata.toml"));
    f.put("gcd.wat", include_str!("../recipes/wat/gcd.wat"));
    f.put("smoke.rs", include_str!("../recipes/wat/smoke.rs"));
    f.put("sentinel", "unchanged");
    f.run(&["build"], true);
    let output = f.0.join("target/igata/igata-gcd/crate/bom.cdx.json");
    fs::remove_file(&output).unwrap();
    std::os::unix::fs::symlink(f.0.join("sentinel"), &output).unwrap();
    f.run(&["generate"], false);
    assert_eq!(f.get("sentinel"), "unchanged");
}

#[test]
fn recipe_relative_adapter_inputs_are_locked() {
    let f = Fixture::new("adapters");
    f.put("guest.wat", "(module)");
    f.put("api.rs", "pub const LIMIT: usize = 5;");
    f.put("wrapper.c", "int wrapper(void) { return 5; }");
    f.put(
        "igata.toml",
        r#"
[package]
name="igata-adapters"
version="0.1.0"
license="MIT"

[build]
system="wat"
artifact="guest.wat"
rust_api="api.rs"
support_files=["wrapper.c"]
"#,
    );
    f.run(&["build"], true);
    f.run(&["generate"], true);
    let lib = f.get("target/igata/igata-adapters/crate/src/lib.rs");
    assert_eq!(lib.matches("pub mod api;").count(), 1);
    assert_eq!(
        f.get("target/igata/igata-adapters/crate/src/api.rs"),
        f.get("api.rs")
    );
    for name in ["api.rs", "wrapper.c"] {
        let original = f.get(name);
        f.put(name, "// changed");
        f.run(&["build", "--locked"], false);
        f.put(name, &original);
    }
    f.run(&["build", "--locked"], true);
}

#[test]
fn pinned_checkout_detects_ignored_and_untracked_inputs_offline() {
    let f = Fixture::new("checkout");
    let source = f.0.join("source");
    fs::create_dir(&source).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(&source)
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    git(&["init", "--quiet", "--object-format=sha1"]);
    f.put("source/.gitignore", "*.h\n");
    git(&["add", ".gitignore"]);
    git(&["commit", "--no-gpg-sign", "-m", "fixture"]);
    let head = git(&["rev-parse", "HEAD"]);
    let rev = head.trim();
    let cache = format!("target/igata/igata-gcd/checkout/{rev}");
    let path = f.0.join(&cache);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::rename(&source, path).unwrap();
    f.put(
        "igata.toml",
        &format!(
            "{}\n[source]\ngit = 'https://example.invalid/repo'\nrev = '{rev}'\n",
            include_str!("../recipes/wat/igata.toml")
        ),
    );
    f.run(&["fetch"], true);
    for file in ["local.h", "other.c", ".gitignore"] {
        let input = format!("{cache}/{file}");
        f.put(&input, "changed\n");
        f.run(&["fetch"], false);
        fs::remove_file(f.0.join(input)).unwrap();
    }
}

#[test]
fn init_from_bundles_pinned_recipes_offline() {
    let f = Fixture::new("templates");
    f.run(
        &["init", "--from", "https://github.com/sqlite/sqlite"],
        true,
    );
    for file in ["igata.toml", "adapter.c", "adapter.h", "api.rs", "smoke.rs"] {
        assert_eq!(
            f.get(file),
            fs::read_to_string(format!("recipes/sqlite-memory/{file}")).unwrap()
        );
    }
    for (source, recipe) in [
        ("https://github.com/lua/lua.git", "lua"),
        ("https://github.com/madler/zlib", "zlib"),
    ] {
        f.run(&["init", recipe, "--from", source], true);
        for file in ["igata.toml", "smoke.rs"] {
            let name = format!("{recipe}/{file}");
            assert_eq!(
                f.get(&name),
                fs::read_to_string(format!("recipes/{name}")).unwrap()
            );
        }
    }
    assert!(!f.0.join("target").exists());
    assert!(!f.0.join("guest.c").exists());
}

#[test]
fn init_rejects_unknown_sources_and_preflights_all_files() {
    let f = Fixture::new("templates-conflict");
    let url = "https://github.com/sqlite/sqlite";
    for args in [
        vec!["init", "--from"],
        vec!["init", "--from", "https://github.com/sqlite/sqlite/other"],
        vec!["init", "--from", url, "--from", url],
        vec!["init", "one", "two"],
    ] {
        f.run(&args, false);
    }
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 0);
    f.put("smoke.rs", "keep");
    f.run(&["init", "--from", url], false);
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 1);
    assert_eq!(f.get("smoke.rs"), "keep");
}

#[cfg(unix)]
#[test]
fn init_preflights_dangling_links_before_writing_support_files() {
    let f = Fixture::new("templates-link");
    std::os::unix::fs::symlink("absent", f.0.join("igata.toml")).unwrap();
    f.run(
        &["init", "--from", "https://github.com/sqlite/sqlite"],
        false,
    );
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 1);
    assert!(f.0.join("igata.toml").is_symlink());
}

#[test]
fn package_split_recipe_without_replacing_workspace() {
    let f = Fixture::new("split-package");
    f.put(
        "igata.toml",
        &format!(
            "{}\n[codegen]\nsplit_crates = 2\n",
            include_str!("../recipes/wat/igata.toml").replace(
                r#"license = "MIT""#,
                "license = \"MIT\"\ndescription = \"Guest GCD for package verification\"",
            )
        ),
    );
    f.put(
        "gcd.wat",
        &include_str!("../recipes/wat/gcd.wat").replacen(
            "(module",
            r#"(module (func (export "extra") (result i32) i32.const 7)"#,
            1,
        ),
    );
    f.put("smoke.rs", include_str!("../recipes/wat/smoke.rs"));
    f.run(&["build"], true);
    let lock = f.get("igata.lock");
    let split = f.get("target/igata/igata-gcd/crate/Cargo.toml");
    assert!(split.contains("igata-group"));
    f.run(&["package", "--locked"], true);
    assert_eq!(f.get("target/igata/igata-gcd/crate/Cargo.toml"), split);
    assert_eq!(f.get("target/igata/igata-gcd/package/igata.lock"), lock);
    let package = f.get("target/igata/igata-gcd/package/Cargo.toml");
    assert!(!package.contains("igata-group"));
    assert!(package.contains("/tests/recipe_0.rs"));
    let verified = "target/igata/igata-gcd/package/target/package/igata-gcd-0.1.0";
    let archived: toml::Table = toml::from_str(&f.get(&format!("{verified}/Cargo.toml"))).unwrap();
    assert_eq!(
        archived["package"]["description"].as_str(),
        Some("Guest GCD for package verification")
    );
    assert_eq!(
        f.get(&format!("{verified}/LICENSE-IGATA")),
        include_str!("../LICENSE")
    );
    f.run(&["test", "--locked"], true);
}
