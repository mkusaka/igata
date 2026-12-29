use std::{fs, process::Command, time::Instant};

#[test]
#[ignore = "manual throughput benchmark, run with --release --ignored --nocapture"]
fn generated_loop_throughput() {
    let dir = std::env::temp_dir().join(format!("igata-throughput-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("input.wasm");
    fs::write(
        &input,
        wat::parse_str(include_str!("fixtures/mix.wat")).unwrap(),
    )
    .unwrap();
    let out = dir.join("guest");
    let profile = std::env::var("IGATA_BENCH_PROFILE").unwrap_or_else(|_| "balanced".into());
    let start = Instant::now();
    igata::generate(
        &input,
        &out,
        &igata::Options {
            profile: profile.clone(),
            ..Default::default()
        },
    )
    .unwrap();
    println!(
        "profile {profile}, one-shot generation {:?}",
        start.elapsed()
    );
    fs::write(
        out.join("src/main.rs"),
        include_str!("fixtures/throughput.in"),
    )
    .unwrap();
    let start = Instant::now();
    assert!(
        Command::new(env!("CARGO"))
            .args([
                "build",
                "--release",
                "--offline",
                "--quiet",
                "--manifest-path"
            ])
            .arg(out.join("Cargo.toml"))
            .env("CARGO_TARGET_DIR", dir.join("target"))
            .status()
            .unwrap()
            .success()
    );
    let binary = dir
        .join("target/release")
        .join(format!("igata-guest{}", std::env::consts::EXE_SUFFIX));
    println!(
        "guest release build {:?}, executable {} bytes",
        start.elapsed(),
        fs::metadata(&binary).unwrap().len()
    );
    assert!(Command::new(binary).status().unwrap().success());
    fs::remove_dir_all(dir).unwrap();
}
