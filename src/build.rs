//! Build recipes are trusted build scripts, like Cargo build.rs files.
//! Only relative input names are recorded, never the developer's checkout path.

mod bindings;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
};

type Res<T> = Result<T, String>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    package: Package,
    #[serde(default)]
    source: Source,
    build: Build,
    #[serde(default)]
    codegen: Codegen,
    #[serde(default)]
    bindings: bindings::Config,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Codegen {
    entry: Vec<String>,
    profile: String,
    jobs: usize,
    split: usize,
    split_crates: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    name: String,
    version: String,
    license: String,
    description: Option<String>,
    #[serde(default)]
    notices: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    git: Option<String>,
    rev: Option<String>,
    #[serde(default)]
    sha256: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Build {
    system: String,
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    flags: Vec<String>,
    #[serde(default)]
    exports: Vec<String>,
    #[serde(default)]
    steps: Vec<Vec<String>>,
    artifact: Option<String>,
    tool_version: Option<String>,
    #[serde(default)]
    tests: Vec<Vec<String>>,
    #[serde(default)]
    benches: Vec<Vec<String>>,
    #[serde(default)]
    rust_tests: Vec<String>,
    rust_api: Option<String>,
    #[serde(default)]
    support_files: Vec<String>,
}

fn io(e: std::io::Error) -> String {
    e.to_string()
}

fn child(parent: &Path, input: &str) -> Res<PathBuf> {
    if input.is_empty()
        || input.starts_with('-')
        || Path::new(input)
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return Err("expected a relative file name without '..'".into());
    }
    Ok(parent.join(input))
}

fn execute(cmd: &mut Command) -> Res<()> {
    if cmd.status().map_err(io)?.success() {
        Ok(())
    } else {
        Err("recipe command failed".into())
    }
}

fn read(cmd: &mut Command) -> Res<String> {
    let out = cmd.output().map_err(io)?;
    if !out.status.success() {
        return Err(format!("{} failed", cmd.get_program().to_string_lossy()));
    }
    String::from_utf8(out.stdout).map_err(|_| "tool output is not UTF-8".into())
}

fn digest(file: &Path) -> Res<String> {
    let mut cmd = if cfg!(target_os = "macos") {
        let mut cmd = Command::new("shasum");
        cmd.args(["-a", "256"]);
        cmd
    } else {
        Command::new("sha256sum")
    };
    let hash = read(cmd.stdin(File::open(file).map_err(io)?))?;
    let hash = hash.split_whitespace().next().unwrap_or_default();
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("invalid SHA-256 result".into());
    }
    Ok(hash.to_owned())
}

fn json_file(path: &Path, data: &Value) -> Res<()> {
    let json = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    replace(path, format!("{json}\n").as_bytes())
}

// Replace a file by name. A pre-existing hard link must never mutate its other names.
fn replace(path: &Path, bytes: &[u8]) -> Res<()> {
    if path.is_symlink() {
        return Err("refusing to replace a symlink".into());
    }
    let tmp = path.with_added_extension(format!("new-{}", std::process::id()));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)
        .map_err(io)?;
    let result = file.write_all(bytes).and_then(|_| {
        drop(file);
        fs::rename(&tmp, path)
    });
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(io)
}

fn git() -> Command {
    let mut cmd = Command::new("git");
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    cmd
}

impl Source {
    fn upstream(&self) -> Res<Option<(&str, &str)>> {
        match (&self.git, &self.rev) {
            (None, None) => Ok(None),
            (Some(url), Some(rev))
                if url.starts_with("https://")
                    && !url.contains(['@', '?', '#'])
                    && rev.len() == 40
                    && rev.bytes().all(|b| b.is_ascii_hexdigit()) =>
            {
                Ok(Some((url, rev)))
            }
            _ => Err("git sources require a public HTTPS URL and a full commit SHA".into()),
        }
    }

    fn fetch(&self, base: &Path, out: &Path) -> Res<PathBuf> {
        let src = if let Some((url, rev)) = self.upstream()? {
            let src = out.join("checkout").join(rev);
            if out.join("checkout").is_symlink()
                || src.is_symlink()
                || src.join(".git").is_symlink()
            {
                return Err("refusing a symlink in the cached checkout".into());
            }
            if !src.exists() {
                fs::create_dir_all(&src).map_err(io)?;
                execute(git().current_dir(&src).args(["init", "--quiet"]))?;
            }
            if !src.join(".git").is_dir() {
                return Err("expected an independent Git checkout".into());
            }
            let head = || read(git().current_dir(&src).args(["rev-parse", "HEAD"]));
            if head().is_err() {
                execute(git().current_dir(&src).args([
                    "fetch",
                    "--depth=1",
                    "--no-tags",
                    url,
                    rev,
                ]))?;
                execute(git().current_dir(&src).args(["checkout", "--detach", rev]))?;
            }
            if head()?.trim() != rev
                || !read(git().current_dir(&src).args([
                    "status",
                    "--porcelain",
                    "--untracked-files=all",
                    "--ignored=matching",
                ]))?
                .is_empty()
            {
                return Err(
                    "cached source differs from pinned revision; move the checkout aside and retry"
                        .into(),
                );
            }
            src
        } else {
            base.to_owned()
        };
        for (name, expected) in &self.sha256 {
            if digest(&child(&src, name)?)? != *expected {
                return Err(format!("SHA-256 mismatch for {name}"));
            }
        }
        Ok(src)
    }
}

// SDK 35 indexes libc headers under wasm32-wasip1. Older distro
// Clang releases still use the original triple for freestanding modules.
fn clang_target() -> &'static str {
    if env::var_os("WASI_SDK_PATH").is_some() {
        "--target=wasm32-wasip1"
    } else {
        "--target=wasm32-wasi"
    }
}

fn compiler(cxx: bool) -> OsString {
    let name = if cxx { "clang++" } else { "clang" };
    env::var_os(if cxx { "IGATA_CXX" } else { "IGATA_CC" })
        .or_else(|| {
            env::var_os("WASI_SDK_PATH")
                .map(|p| PathBuf::from(p).join("bin").join(name).into_os_string())
        })
        .unwrap_or_else(|| name.into())
}

fn command(src: &Path, base: &Path, work: &Path, argv: &[String]) -> Res<Command> {
    let (program, args) = argv.split_first().ok_or("empty recipe command")?;
    let mut cmd = Command::new(program);
    cmd.current_dir(src)
        .env("IGATA_RECIPE", base)
        .env("IGATA_WORK", work)
        .env("IGATA_WASM", work.join("guest.wasm"))
        .env("IGATA_CRATE", work.join("crate"))
        .env("CC", compiler(false))
        .env("CXX", compiler(true))
        .env("SOURCE_DATE_EPOCH", "0")
        .stdin(Stdio::null())
        .args(args);
    Ok(cmd)
}

impl Build {
    fn compile(&self, src: &Path, base: &Path, work: &Path) -> Res<String> {
        let wasm = work.join("guest.wasm");
        let cxx = self.system == "clang++";
        let mut tool = self.system.clone();
        if matches!(self.system.as_str(), "clang" | "clang++") {
            let line = read(Command::new(compiler(cxx)).arg("--version"))?;
            // Keep only the numeric version. Vendor banners can contain paths.
            tool = format!(
                "{} {}",
                self.system,
                line.split_whitespace()
                    .find(|s| s.as_bytes().first().is_some_and(u8::is_ascii_digit))
                    .unwrap_or("unknown")
                    .trim_matches(|c: char| !c.is_ascii_digit() && c != '.')
            );
            if self
                .tool_version
                .as_ref()
                .is_some_and(|v| tool != format!("{} {v}", self.system))
            {
                return Err(format!("compiler pin mismatch, found {tool}"));
            }
        } else if self.tool_version.is_some() {
            return Err("tool_version requires clang or clang++".into());
        }
        if wasm.exists() {
            fs::remove_file(&wasm).map_err(io)?;
        }
        for step in &self.steps {
            execute(&mut command(src, base, work, step)?)?;
        }
        match self.system.as_str() {
            "clang" | "clang++" => {
                let mut cmd = Command::new(compiler(cxx));
                cmd.current_dir(src)
                    .env("SOURCE_DATE_EPOCH", "0")
                    .args([clang_target(), "-O3", "-Wl,--no-entry", "-Wl,--strip-all"])
                    .arg(format!("-ffile-prefix-map={}=.", src.display()))
                    .args(&self.flags);
                for export in &self.exports {
                    if !bindings::ident(export) {
                        return Err("expected an identifier in exports".into());
                    }
                    cmd.arg(format!("-Wl,--export={export}"));
                }
                for file in &self.files {
                    child(src, file)?;
                    cmd.arg(file);
                }
                execute(cmd.arg("-o").arg(&wasm))?;
            }
            "wasm" | "wat" => {
                let file = self.artifact.as_deref().ok_or("missing build.artifact")?;
                let bytes = wat::parse_file(child(src, file)?).map_err(|e| e.to_string())?;
                fs::write(&wasm, bytes).map_err(io)?;
            }
            "custom" | "cmake" | "make" | "autotools" | "meson" | "ninja" | "bazel" | "cargo" => {
                if self.steps.is_empty() {
                    return Err("non-Clang builds require explicit build.steps".into());
                }
                if let Some(artifact) = &self.artifact {
                    fs::copy(child(src, artifact)?, &wasm).map_err(io)?;
                }
            }
            _ => return Err("unsupported build system".into()),
        }
        if !wasm.is_file() {
            return Err("build did not produce guest.wasm".into());
        }
        Ok(tool)
    }
}

fn init(args: &[String]) -> Res<()> {
    let mut directory = None;
    let mut source = None;
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        match arg {
            "--from" if source.is_none() => {
                source = Some(args.next().ok_or("missing repository after --from")?);
            }
            path if !path.starts_with('-') && directory.is_none() => directory = Some(path),
            _ => return Err("usage: igata init [--from URL] [DIRECTORY]".into()),
        }
    }

    // Keep the reviewed inputs in the compiler package. Initialization is offline.
    macro_rules! template {
        ($recipe:literal, $($file:literal),+) => {
            &[$(($file, include_str!(concat!("../recipes/", $recipe, "/", $file)))),+]
        };
    }
    let files: &[(&str, &str)] = match source.map(|url| url.strip_suffix(".git").unwrap_or(url)) {
        Some("https://github.com/sqlite/sqlite") => template!(
            "sqlite-memory",
            "adapter.c",
            "adapter.h",
            "api.rs",
            "smoke.rs",
            "igata.toml"
        ),
        Some("https://github.com/lua/lua") => template!("lua", "smoke.rs", "igata.toml"),
        Some("https://github.com/madler/zlib") => template!("zlib", "smoke.rs", "igata.toml"),
        Some(_) => {
            return Err("no bundled recipe for this URL (supported: SQLite, Lua, zlib)".into());
        }
        None => &[
            (
                "igata.toml",
                r#"[package]
name = "igata-example"
version = "0.1.0"
license = "MIT"

[build]
system = "clang"
files = ["guest.c"]
flags = ["-nostdlib"]
exports = ["add"]

[bindings]
headers = ["guest.c"]
include = ["add"]
"#,
            ),
            (
                "guest.c",
                "unsigned add(unsigned a, unsigned b) { return a + b; }\n",
            ),
        ],
    };
    let base = Path::new(directory.unwrap_or("."));
    fs::create_dir_all(base).map_err(io)?;
    for (name, _) in files {
        match base.join(name).symlink_metadata() {
            Ok(_) => return Err(format!("refusing to overwrite {name}")),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => (),
            Err(err) => return Err(io(err)),
        }
    }
    for (name, body) in files {
        let path = base.join(name);
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .map_err(io)?
            .write_all(body.as_bytes())
            .map_err(io)?;
    }
    Ok(())
}

fn diff(path: &Path, new: &Value) -> Res<()> {
    let old: Value =
        serde_json::from_str(&fs::read_to_string(path).map_err(io)?).map_err(|e| e.to_string())?;
    let old = old.as_object().ok_or("expected a JSON API object")?;
    let new = new.as_object().ok_or("invalid bindings metadata")?;
    for k in old.keys() {
        match new.get(k) {
            None => println!("- {k}"),
            Some(v) if v != &old[k] => println!("~ {k}"),
            _ => (),
        }
    }
    for k in new.keys().filter(|k| !old.contains_key(*k)) {
        println!("+ {k}");
    }
    if old == new {
        Ok(())
    } else {
        Err("API drift".into())
    }
}

impl Recipe {
    fn inputs(&self, src: &Path, base: &Path) -> Res<Value> {
        let mut inputs = BTreeMap::new();
        let files = self.build.files.iter().chain(&self.package.notices);
        for name in files {
            inputs.insert(format!("source/{name}"), digest(&child(src, name)?)?);
        }
        if matches!(self.build.system.as_str(), "wat" | "wasm")
            && let Some(name) = &self.build.artifact
        {
            inputs.insert(format!("source/{name}"), digest(&child(src, name)?)?);
        }
        for name in &self.bindings.headers {
            let (origin, path) = if self.bindings.recipe_relative {
                ("recipe", base)
            } else {
                ("source", src)
            };
            inputs.insert(format!("{origin}/{name}"), digest(&child(path, name)?)?);
        }
        for name in self
            .build
            .rust_tests
            .iter()
            .chain(&self.build.support_files)
            .chain(&self.build.rust_api)
        {
            inputs.insert(format!("recipe/{name}"), digest(&child(base, name)?)?);
        }
        Ok(json!(inputs))
    }

    fn emit(
        &self,
        src: &Path,
        base: &Path,
        work: &Path,
        wasm: &Path,
        lock: &Value,
        packaging: bool,
    ) -> crate::Res<PathBuf> {
        // Cargo cannot publish the generated workspace's local path dependencies.
        // Keep its tests and build cache intact while emitting a standalone crate.
        let standalone = packaging && self.codegen.split_crates > 1;
        let out = work.join(if standalone { "package" } else { "crate" });
        let pkg = &self.package;
        let options = crate::Options {
            entries: self.codegen.entry.clone(),
            jobs: self.codegen.jobs,
            split: self.codegen.split,
            split_crates: if standalone {
                0
            } else {
                self.codegen.split_crates
            },
            profile: self.codegen.profile.clone(),
            ..Default::default()
        };
        let generated = crate::emit(wasm, &out, &options)?;
        let mut stage = crate::output::Output::new(&out)?;
        let manifest = out.join("Cargo.toml");
        let mut toml: toml::Table = toml::from_str(&fs::read_to_string(&manifest).map_err(io)?)
            .map_err(|e| e.to_string())?;
        let package = toml
            .get_mut("package")
            .and_then(|p| p.as_table_mut())
            .ok_or("invalid guest manifest")?;
        for (key, value) in [
            ("name", &pkg.name),
            ("version", &pkg.version),
            ("license", &pkg.license),
        ] {
            package.insert(key.into(), toml::Value::String(value.clone()));
        }
        if let Some(description) = &pkg.description {
            package.insert(
                "description".into(),
                toml::Value::String(description.clone()),
            );
        }
        // Explicit test targets keep files from a previous recipe revision out
        // of Cargo discovery. A stale build.rs must never be executed.
        for field in [
            "autotests",
            "autobins",
            "autoexamples",
            "autobenches",
            "build",
        ] {
            package.insert(field.into(), toml::Value::Boolean(false));
        }
        // Cargo include entries follow gitignore syntax. Anchor every path at
        // the root and include only files emitted for this particular guest.
        let mut include = vec![
            "/api.json".to_owned(),
            "/igata.lock".into(),
            "/bom.cdx.json".into(),
            "/LICENSE-IGATA".into(),
        ];
        for file in generated {
            if file.starts_with("src") {
                include.push(format!("/{}", file.to_string_lossy().replace('\\', "/")));
            }
        }
        if !self.bindings.headers.is_empty() {
            include.push("/src/bindings.rs".into());
        }
        if self.build.rust_api.is_some() {
            include.push("/src/api.rs".into());
        }
        include.extend((0..pkg.notices.len()).map(|i| format!("/NOTICE-{i}")));
        include.extend((0..self.build.rust_tests.len()).map(|i| format!("/tests/recipe_{i}.rs")));
        package.insert("include".into(), toml::Value::try_from(include)?);
        let tests: Vec<_> = (0..self.build.rust_tests.len())
            .map(|i| {
                let mut test = toml::Table::new();
                test.insert("name".into(), toml::Value::String(format!("recipe_{i}")));
                test.insert(
                    "path".into(),
                    toml::Value::String(format!("tests/recipe_{i}.rs")),
                );
                toml::Value::Table(test)
            })
            .collect();
        if !tests.is_empty() {
            toml.insert("test".into(), toml::Value::Array(tests));
        }
        stage.put(&manifest, toml::to_string(&toml)?)?;
        if !self.bindings.headers.is_empty() || self.build.rust_api.is_some() {
            let lib = out.join("src/lib.rs");
            let mut source = fs::read_to_string(&lib)?;
            if !self.bindings.headers.is_empty() {
                stage.put(
                    &out.join("src/bindings.rs"),
                    fs::read(work.join("bindings.rs"))?,
                )?;
                source.push_str("\npub mod bindings;\n");
            }
            if let Some(api) = &self.build.rust_api {
                stage.put(&out.join("src/api.rs"), fs::read(child(base, api)?)?)?;
                source.push_str("\npub mod api;\n");
            }
            stage.put(&lib, source)?;
        }
        stage.put(&out.join("api.json"), fs::read(work.join("api.json"))?)?;
        stage.put(&out.join("LICENSE-IGATA"), include_str!("../LICENSE"))?;
        for (i, notice) in pkg.notices.iter().enumerate() {
            stage.put(
                &out.join(format!("NOTICE-{i}")),
                fs::read(child(src, notice)?)?,
            )?;
        }
        for (i, test) in self.build.rust_tests.iter().enumerate() {
            stage.put(
                &out.join(format!("tests/recipe_{i}.rs")),
                fs::read(child(base, test)?)?,
            )?;
        }
        let inventory = json!({
            "bomFormat":"CycloneDX","specVersion":"1.5","version":1,
            "metadata":{"component":{"type":"library","name":pkg.name,"version":pkg.version,
                "licenses":[{"expression":pkg.license}]}},
            "components":[{"type":"file","name":"guest.wasm",
                "hashes":[{"alg":"SHA-256","content":lock["wasm_sha256"]}]}]
        });
        for (name, value) in [("igata.lock", lock), ("bom.cdx.json", &inventory)] {
            stage.put(
                &out.join(name),
                format!("{}\n", serde_json::to_string_pretty(value)?),
            )?;
        }
        stage.commit()?;
        Ok(out)
    }
}

/// Run a trusted recipe command. Pass the subcommand as argv[0].
pub fn run(args: &[String]) -> Res<()> {
    let Some(cmd) = args.first().map(String::as_str) else {
        return Err("missing recipe command".into());
    };
    if cmd == "init" {
        return init(&args[1..]);
    }
    let locked = args.iter().any(|s| s == "--locked");
    let mut rest = args[1..].iter().filter(|s| s.as_str() != "--locked");
    if !matches!(
        cmd,
        "fetch"
            | "update-check"
            | "build"
            | "generate"
            | "test"
            | "package"
            | "bindgen"
            | "api-diff"
            | "recipe-bench"
    ) {
        return Err(format!("unknown command: {cmd}"));
    }
    let file = Path::new(rest.next().map(String::as_str).unwrap_or("igata.toml"))
        .canonicalize()
        .map_err(io)?;
    let base = file.parent().ok_or("missing recipe directory")?;
    if rest.next().is_some() {
        return Err("unexpected extra argument".into());
    }
    let recipe: Recipe = toml::from_str(&fs::read_to_string(&file).map_err(io)?)
        .map_err(|e| format!("invalid recipe: {e}"))?;
    let name = &recipe.package.name;
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("invalid package name".into());
    }
    if cmd == "update-check" {
        let (url, pinned) = recipe.source.upstream()?.ok_or("expected Git source")?;
        let remote = read(git().args(["ls-remote", url, "HEAD"]))?;
        let current = remote.split_whitespace().next().ok_or("no upstream HEAD")?;
        println!("{name}: pinned {pinned}, upstream HEAD {current}");
        return if current == pinned {
            Ok(())
        } else {
            Err("upstream HEAD differs from pin".into())
        };
    }
    let mut work = base.to_owned();
    for component in ["target", "igata", name.as_str()] {
        work.push(component);
        if work.is_symlink() {
            return Err("refusing a symlink in the recipe work directory".into());
        }
        fs::create_dir_all(&work).map_err(io)?;
    }
    let src = recipe.source.fetch(base, &work)?;
    if cmd == "fetch" {
        return Ok(());
    }
    let build = &recipe.build;
    let headers = if recipe.bindings.recipe_relative {
        base
    } else {
        &src
    };
    let generate =
        || bindings::generate(&recipe.bindings, headers, &work, build.system == "clang++");
    if cmd == "api-diff" || cmd == "bindgen" {
        let api = generate()?;
        return if cmd == "api-diff" {
            diff(&base.join("api.json"), &api)
        } else {
            Ok(())
        };
    }
    let wasm = work.join("guest.wasm");
    let lock_path = base.join("igata.lock");
    let before: Option<Value> = if locked || cmd == "generate" {
        Some(
            serde_json::from_str(&fs::read_to_string(&lock_path).map_err(io)?)
                .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };
    let recipe_hash = digest(&file)?;
    let inputs = recipe.inputs(&src, base)?;
    if before
        .as_ref()
        .is_some_and(|v| v["inputs"] != inputs || v["recipe_sha256"] != recipe_hash)
    {
        return Err("igata.lock differs from recipe inputs".into());
    }
    let tool = if cmd == "generate" {
        before
            .as_ref()
            .and_then(|v| v["tool"].as_str())
            .ok_or("missing locked compiler")?
            .to_owned()
    } else {
        build.compile(&src, base, &work)?
    };
    generate()?;
    let lock = json!({
        "format": 2, "inputs":inputs, "igata": env!("CARGO_PKG_VERSION"), "tool": tool,
        "git":recipe.source.git,"revision":recipe.source.rev,
        "recipe_sha256": recipe_hash, "wasm_sha256":digest(&wasm)?,
        "api_sha256":digest(&work.join("api.json"))?,
    });
    if before.is_some_and(|v| v != lock) {
        return Err("igata.lock differs from build output".into());
    }
    let out = recipe
        .emit(&src, base, &work, &wasm, &lock, cmd == "package")
        .map_err(|e| e.to_string())?;
    if !locked && cmd != "generate" {
        json_file(&lock_path, &lock)?;
    }
    let (steps, cargo_cmd) = match cmd {
        "test" => (&build.tests, "test"),
        "recipe-bench" => (&build.benches, "bench"),
        "package" => (&build.tests, "package"),
        _ => return Ok(()),
    };
    for step in steps {
        execute(&mut command(&src, base, &work, step)?)?;
    }
    let mut cargo = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo.current_dir(out).args([cargo_cmd, "--offline"]);
    if cmd == "package" {
        cargo.arg("--allow-dirty");
    }
    execute(&mut cargo)
}
