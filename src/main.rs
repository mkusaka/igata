#![forbid(unsafe_code)]
mod runner;
use std::path::Path;
fn main() {
    if let Err(e) = run() {
        eprintln!("igata: {e}");
        std::process::exit(1)
    }
}
#[cfg(feature = "components")]
fn link_component(args: &[String]) -> Result<(), String> {
    use std::collections::BTreeMap;
    use std::fs;
    let input = args.first().ok_or("expected component input")?;
    let mut output = None;
    let mut providers = BTreeMap::new();
    let mut args = args[1..].iter();
    while let Some(key) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| format!("missing value for {key}"))?;
        match key.as_str() {
            "-o" | "--output" if output.is_none() => output = Some(value),
            "--import" => {
                let (name, file) = value.split_once('=').ok_or("expected NAME=FILE")?;
                let bytes = fs::read(file).map_err(|e| e.to_string())?;
                if providers.insert(name.to_owned(), bytes).is_some() {
                    return Err(format!("duplicate component import {name}"));
                }
            }
            _ => return Err(format!("unexpected link-component option {key}")),
        }
    }
    let output = output.ok_or("expected -o OUTPUT")?;
    if providers.is_empty() {
        return Err("expected --import NAME=FILE".into());
    }
    let bytes = fs::read(input).map_err(|e| e.to_string())?;
    let bound = igata::component::bind_imports(&bytes, &providers)?;
    fs::write(output, bound).map_err(|e| e.to_string())
}

#[cfg(feature = "components")]
fn link_dylink(args: &[String]) -> Result<(), String> {
    let mut layout = igata::dylink::Layout::default();
    let mut output = None;
    let mut libraries = vec![args.first().ok_or("expected ROOT=FILE")?];
    let mut args = args[1..].iter();
    while let Some(key) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| format!("missing value for {key}"))?;
        let count = || value.parse().map_err(|_| format!("invalid size for {key}"));
        match key.as_str() {
            "-o" | "--output" if output.is_none() => output = Some(value),
            "--library" => libraries.push(value),
            "--stack-bytes" => layout.stack_bytes = count()?,
            "--heap-bytes" => layout.heap_bytes = count()?,
            "--spare-table-entries" => layout.spare_table_entries = count()?,
            _ => return Err(format!("unexpected link-dylink option {key}")),
        }
    }
    let output = output.ok_or("expected -o OUTPUT")?;
    let mut inputs = Vec::new();
    for library in libraries {
        let (name, file) = library
            .split_once('=')
            .filter(|(name, path)| !name.is_empty() && !path.is_empty())
            .ok_or("expected NAME=FILE")?;
        let data = std::fs::read(file).map_err(|e| e.to_string())?;
        inputs.push((
            name,
            wat::parse_bytes(&data)
                .map_err(|e| e.to_string())?
                .into_owned(),
        ));
    }
    let modules = inputs
        .iter()
        .map(|(name, bytes)| (*name, bytes.as_slice()))
        .collect::<Vec<_>>();
    let image = igata::dylink::link(modules[0].0, &modules, layout)?;
    std::fs::write(output, image.wasm).map_err(|e| e.to_string())
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        #[cfg(feature = "components")]
        Some("link-dylink") => link_dylink(&args[1..]),
        Some("capi") => {
            let input = Path::new(args.get(1).ok_or("expected module")?);
            let dir = match &args[2..] {
                [] => input.with_extension("igata"),
                [key, path] if key == "-o" || key == "--output" => std::path::PathBuf::from(path),
                _ => return Err("expected capi INPUT [-o DIR]".into()),
            };
            igata::c_api::generate(input, &dir)
        }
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
                    "--profile-funcs" => o.profile_funcs = true,
                    "--type-provider" => {
                        let (key, path) =
                            value()?.split_once('=').ok_or("expected NAME=PROVIDER")?;
                        if o.type_providers
                            .insert(
                                key.to_owned(),
                                igata::type_provider(
                                    &std::fs::read(path).map_err(|e| e.to_string())?,
                                )?,
                            )
                            .is_some()
                        {
                            return Err("duplicate provider".into());
                        }
                    }
                    "--binary-draft" => o.binary_draft = value()?.clone(),
                    "--wasm-profile" => o.wasm_profile = value()?.clone(),
                    "--relaxed-dead-code" => o.relaxed_dead_code = true,
                    "--debug-map" => o.debug_map = true,
                    "--hot-funcs" => {
                        let data = std::fs::read_to_string(value()?).map_err(|e| e.to_string())?;
                        let mut counts = vec![];
                        for line in data.lines() {
                            let mut it = line.split_ascii_whitespace();
                            let id: usize = it
                                .next()
                                .and_then(|n| n.parse().ok())
                                .ok_or("invalid profile id")?;
                            let n: u64 = it
                                .next()
                                .and_then(|n| n.parse().ok())
                                .ok_or("invalid profile count")?;
                            if it.next().is_some() {
                                return Err("unexpected profile field".into());
                            }
                            counts.push((n, id));
                        }
                        let threshold = counts
                            .iter()
                            .map(|x| x.0)
                            .max()
                            .unwrap_or(0)
                            .div_ceil(100)
                            .max(1);
                        o.hot_funcs
                            .extend(counts.into_iter().filter(|x| x.0 >= threshold).map(|x| x.1));
                    }
                    "--extract-core" => {
                        o.extract_core = Some(value()?.parse().map_err(|_| "invalid core index")?)
                    }
                    "--forward-invoke" => o.forward_invoke.push(value()?.clone()),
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
        #[cfg(feature = "wit")]
        Some("wit") => {
            if args.len() != 2 {
                return Err("expected wit INPUT".into());
            }
            print!("{}", igata::component::wit(Path::new(&args[1]))?);
            Ok(())
        }
        Some("reflect") => {
            let p = args.get(1).ok_or("expected module")?;
            let esm = match &args[2..] {
                [] => false,
                [flag] if flag == "--esm" => true,
                _ => return Err("expected --esm".into()),
            };
            println!("{}", igata::interface(Path::new(p), esm)?);
            Ok(())
        }
        Some("inspect") => igata::inspect(Path::new(args.get(1).ok_or("expected module")?)),
        #[cfg(feature = "components")]
        Some("component") => runner::run(&args),
        #[cfg(feature = "components")]
        Some("link-component") => link_component(&args[1..]),
        Some("run" | "bench") => runner::run(&args),
        None | Some("help" | "--help" | "-h") => {
            println!("igata compile INPUT [-o DIR] [--extract-core INDEX] [--entry EXPORT] [--forward-invoke NAME] [--jobs N] [--split N] [--split-crates N] [--profile balanced|speed|size|fast-build] [--debug-map] [--binary-draft flexible-vectors|stringref|type-imports|jit-interface] [--type-provider NAME=PROVIDER] [--wasm-profile full|core3|legacy-eh|threads-v1|shared-draft|scalar|deterministic] [--relaxed-dead-code] [--profile-funcs] [--hot-funcs FILE]
igata capi INPUT [-o DIR]
igata link-dylink ROOT=FILE [--library NAME=FILE] -o OUTPUT [--stack-bytes N] [--heap-bytes N] [--spare-table-entries N] (requires components)
igata inspect INPUT
igata reflect INPUT [--esm]
igata wit INPUT (requires wit)
igata link-component INPUT --import NAME=FILE... -o OUTPUT (requires components)
igata component INPUT [EXPORT [VALUES...]] [--arg TEXT] [--env KEY=VALUE] [--stdin TEXT] (requires components)
igata run|bench INPUT [EXPORT [ARGS...]] [--profile-funcs FILE] [--fuel N] [--timeout-ms N] [--hard-timeout-ms N] [--stdin-file FILE] [--mount NAME=FILE] [--mount-dir NAME=DIR]
igata init [--from URL] [DIRECTORY]
igata fetch|build|generate|bindgen|test|package|update-check|api-diff [RECIPE]");
            Ok(())
        }
        Some(_) => igata::build::run(&args),
    }
}
