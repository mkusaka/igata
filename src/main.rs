#![forbid(unsafe_code)]
mod runner;
use std::path::Path;
fn main() {
    if let Err(e) = run() {
        eprintln!("igata: {e}");
        std::process::exit(1)
    }
}
fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("compile") => {
            let mut o = igata::Options::default();
            let mut input = None;
            let mut output = None;
            let mut it = args[1..].iter();
            while let Some(key) = it.next() {
                let mut value = || it.next().ok_or_else(|| format!("missing value for {key}"));
                match key.as_str() {
                    "--split-crates" => {
                        o.split_crates = value()?.parse().map_err(|_| "invalid crate count")?
                    }
                    "--entry" => o.entries.push(value()?.clone()),
                    "--profile" => o.profile = value()?.clone(),
                    "--jobs" => o.jobs = value()?.parse().map_err(|_| "invalid worker count")?,
                    "--split" => o.split = value()?.parse().map_err(|_| "invalid split size")?,
                    "-o" | "--output" => output = Some(value()?),
                    _ if !key.starts_with('-') && input.is_none() => input = Some(key),
                    _ => return Err(format!("unexpected argument {key}")),
                }
            }
            let input = Path::new(input.ok_or("expected module")?);
            let dir = output
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| input.with_extension("igata"));
            igata::generate(input, &dir, &o)
        }
        Some("inspect") => igata::inspect(Path::new(args.get(1).ok_or("expected module")?)),
        Some("run" | "bench") => runner::run(&args),
        None | Some("help" | "--help" | "-h") => {
            println!("igata compile INPUT [-o DIR] [--entry EXPORT] [--jobs N] [--split N] [--split-crates N] [--profile balanced|speed|size|fast-build]
igata inspect INPUT
igata run|bench INPUT [EXPORT [ARGS...]]
igata init|fetch|build|generate|bindgen|test|package|update-check|api-diff [RECIPE]");
            Ok(())
        }
        Some(_) => igata::build::run(&args),
    }
}
