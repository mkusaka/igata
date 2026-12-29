//! One-shot compilation and execution. The guest never receives a command line,
//! environment or file descriptor from the host unless explicitly configured.
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, String> {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        for n in 0..128 {
            let dir = env::temp_dir().join(format!("igata-run-{}-{n}", std::process::id()));
            match builder.create(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("create runner directory: {e}")),
            }
        }
        Err("no free runner directory".into())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Default)]
struct Config {
    export: Option<String>,
    raw: Vec<u64>,
    iterations: Option<u64>,
    pages: Option<u32>,
    fuel: Option<u64>,
    timeout: Option<u64>,
    depth: Option<u32>,
    output: Option<usize>,
    scratch: Option<usize>,
    stdin: Option<String>,
    args: Vec<String>,
    vars: Vec<(String, String)>,
    mounts: Vec<(String, PathBuf)>,
}

fn number<T: std::str::FromStr>(key: &str, s: &str) -> Result<T, String> {
    s.parse().map_err(|_| format!("invalid number for {key}"))
}

fn parse(args: &[String], bench: bool) -> Result<Config, String> {
    let mut c = Config::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if !arg.starts_with("--") {
            if c.export.is_none() {
                c.export = Some(arg.clone());
            } else if let Some(hex) = arg.strip_prefix("0x") {
                c.raw.push(
                    u64::from_str_radix(hex, 16).map_err(|_| "invalid hexadecimal argument")?,
                );
            } else {
                c.raw.push(number("guest argument", arg)?);
            }
            continue;
        }
        let val = iter
            .next()
            .ok_or_else(|| format!("missing value for {arg}"))?;
        match arg.as_str() {
            "--pages" => c.pages = Some(number(arg, val)?),
            "--fuel" => c.fuel = Some(number(arg, val)?),
            "--timeout-ms" => c.timeout = Some(number(arg, val)?),
            "--depth" => c.depth = Some(number(arg, val)?),
            "--output-limit" => c.output = Some(number(arg, val)?),
            "--scratch" => c.scratch = Some(number(arg, val)?),
            "--iterations" if bench => {
                let n = number(arg, val)?;
                if n == 0 {
                    return Err("iterations must be positive".into());
                }
                c.iterations = Some(n);
            }
            "--stdin" => c.stdin = Some(val.clone()),
            "--arg" => c.args.push(val.clone()),
            "--env" => {
                let (k, v) = val.split_once('=').ok_or("expected --env KEY=VALUE")?;
                if k.is_empty() {
                    return Err("empty variable name".into());
                }
                c.vars.push((k.into(), v.into()));
            }
            "--mount" => {
                let (k, v) = val.split_once('=').ok_or("expected --mount NAME=FILE")?;
                if k.is_empty() || v.is_empty() {
                    return Err("missing mount name or source".into());
                }
                c.mounts.push((k.into(), v.into()));
            }
            _ => return Err(format!("unsupported option {arg}")),
        }
    }
    Ok(c)
}

pub fn run(args: &[String]) -> Result<(), String> {
    let input = args
        .get(1)
        .ok_or("expected run|bench INPUT [EXPORT [RAW_U64...]] [options]")?;
    let bench = args[0] == "bench";
    let c = parse(&args[2..], bench)?;
    let scratch = Scratch::new()?;
    let dir = &scratch.0;
    let start = Instant::now();
    igata::compile(Path::new(input), dir)?;
    let generation = start.elapsed();
    fs::write(dir.join("src/main.rs"), include_str!("runner.in")).map_err(|e| e.to_string())?;
    let target = dir.join("target");
    let start = Instant::now();
    let mut cargo = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo
        .args(["build", "--quiet", "--offline", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&target);
    if bench {
        cargo.arg("--release");
    }
    if !cargo
        .status()
        .map_err(|e| format!("start Cargo: {e}"))?
        .success()
    {
        return Err("guest build failed".into());
    }
    if bench {
        eprintln!(
            "generate_us={} build_us={}",
            generation.as_micros(),
            start.elapsed().as_micros()
        );
    }
    let program = target
        .join(if bench { "release" } else { "debug" })
        .join(format!("igata-guest{}", env::consts::EXE_SUFFIX));
    let mut child = Command::new(program);
    child
        .arg(if bench { "bench" } else { "run" })
        .arg(
            c.iterations
                .unwrap_or(if bench { 1000 } else { 1 })
                .to_string(),
        )
        .arg(c.export.as_deref().unwrap_or("_start"));
    for (key, val) in [
        ("pages", c.pages.map(u64::from)),
        ("fuel", c.fuel),
        ("timeout", c.timeout),
        ("depth", c.depth.map(u64::from)),
        ("output", c.output.map(|n| n as u64)),
        ("scratch", c.scratch.map(|n| n as u64)),
    ] {
        if let Some(n) = val {
            child.arg(key).arg(n.to_string());
        }
    }
    if let Some(input) = c.stdin {
        child.arg("stdin").arg(input);
    }
    for a in c.raw {
        child.arg("raw").arg(a.to_string());
    }
    for arg in c.args {
        child.arg("arg").arg(arg);
    }
    for (k, v) in c.vars {
        child.arg("env").arg(k).arg(v);
    }
    for (name, file) in c.mounts {
        child.arg("mount").arg(name).arg(file);
    }
    let status = child.status().map_err(|e| format!("start guest: {e}"))?;
    if !status.success() {
        return Err(format!("guest failed ({status})"));
    }
    Ok(())
}
