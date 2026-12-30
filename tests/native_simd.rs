//! Run with cargo test --release --test native_simd -- --ignored --nocapture.
//! Both builds use the same generated source and receive identical inputs.
use std::{fs, path::Path, process::Command};

struct Scratch<'a>(&'a Path);

impl Drop for Scratch<'_> {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0);
    }
}

const MODULE: &str = r#"(module
    (memory 1)
    (func (export "mix") (param $seed i32) (param $n i32)
      (local $x v128) (local $y v128)
      local.get $seed i32x4.splat local.set $x
      v128.const i32x4 1 0x89abcdef 0x80000000 0xffffffff local.set $y
      loop $again
        local.get $x local.get $y i32x4.add
        v128.const i32x4 0xfeedbeef 0x01234567 0x76543210 0x9abcdef0
        v128.xor local.set $x
        local.get $y local.get $x i32x4.sub local.set $y
        local.get $n i32.const 1 i32.sub local.tee $n br_if $again
      end
      i32.const 0 local.get $x v128.store
      i32.const 16 local.get $y v128.store))"#;

const DRIVER: &str = r#"
use igata_guest::{Instance, Limits};
use std::{hint::black_box, time::Instant};

const N: i32 = 500_000;
fn reference(seed: u32) -> [u32; 8] {
    let mut x = [seed; 4];
    let mut y = [1u32, 0x89abcdef, 0x80000000, 0xffffffff];
    let mask = [0xfeedbeef, 0x01234567, 0x76543210, 0x9abcdef0];
    for _ in 0..N {
        for k in 0..4 {
            x[k] = x[k].wrapping_add(y[k]) ^ mask[k];
            y[k] = y[k].wrapping_sub(x[k]);
        }
    }
    [x[0], x[1], x[2], x[3], y[0], y[1], y[2], y[3]]
}

fn main() {
    let mut vm = Instance::new((), Limits { fuel: u64::MAX, ..Limits::default() }).unwrap();
    vm.export_mix(0, 1024).unwrap();
    let mut samples = [0u128; 11];
    let mut checksum = 0u64;
    for (i, elapsed) in samples.iter_mut().enumerate() {
        let seed = (i as u32).wrapping_mul(0x9e3779b9);
        let expected = reference(black_box(seed));
        let start = Instant::now();
        vm.export_mix(black_box(seed as i32), black_box(N)).unwrap();
        *elapsed = start.elapsed().as_nanos();
        for (word, value) in vm.rt.memory[..32].chunks_exact(4).zip(expected) {
            let actual = u32::from_le_bytes(word.try_into().unwrap());
            assert_eq!(actual, value, "seed {seed}");
            checksum = checksum.rotate_left(7) ^ u64::from(actual);
        }
    }
    samples.sort_unstable();
    println!("{} {}", checksum, samples[samples.len()/2] as f64 / N as f64);
}
"#;

#[test]
#[ignore = "manual release benchmark of generated portable and native SIMD"]
fn generated_vector_loop() {
    measure("mix", MODULE, DRIVER);
}

#[test]
#[ignore = "manual release benchmark of generated integer compare, multiply and abs"]
fn generated_compare_loop() {
    let module = MODULE.replace("local.get $x local.get $y i32x4.add",
        "local.get $x local.get $y i32x4.mul i32x4.abs local.get $x local.get $y i32x4.lt_u v128.xor");
    let driver = DRIVER.replace("x[k].wrapping_add(y[k])",
        "(x[k].wrapping_mul(y[k]) as i32).wrapping_abs() as u32 ^ 0u32.wrapping_sub((x[k]<y[k]) as u32)");
    measure("compare", &module, &driver);
}

fn measure(name: &str, module: &str, driver: &str) {
    let root = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("igata-native-simd-{name}-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let _scratch = Scratch(&root);
    let guest = root.join("guest");
    let input = root.join("simd.wat");
    fs::write(&input, module).unwrap();
    igata::compile(&input, &guest).unwrap();
    fs::write(guest.join("src/main.rs"), driver).unwrap();
    let run = |native| {
        let mut cmd = Command::new(env!("CARGO"));
        cmd.args([
            "run",
            "--offline",
            "--release",
            "--quiet",
            "--no-default-features",
            "--manifest-path",
        ])
        .arg(guest.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", root.join("target"));
        if native {
            cmd.args(["--features", "native-simd"]);
        }
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8(out.stdout).unwrap();
        let (check, median) = stdout.trim().split_once(' ').unwrap();
        (
            check.parse::<u64>().unwrap(),
            median.parse::<f64>().unwrap(),
        )
    };
    let (checksum, portable) = run(false);
    let (actual, native) = run(true);
    assert_eq!(checksum, actual);
    println!("SIMD {name} loop, median of 11 runs × 500,000 iterations, checksum {checksum:#x}");
    println!(
        "portable {portable:.3} ns/iteration, native-simd {native:.3} ns/iteration, portable/native {:.2}x",
        portable / native
    );
}

#[test]
#[ignore = "release benchmark of floating-point SIMD conversions and arithmetic"]
fn generated_floating_loop() {
    let module = MODULE.replace(
        "local.get $x local.get $y i32x4.add",
        "local.get $x f32x4.convert_i32x4_u local.get $y f32x4.convert_i32x4_u
        f32x4.add f32x4.sqrt v128.const f32x4 11 13 17 19 f32x4.mul i32x4.trunc_sat_f32x4_u",
    );
    let driver = DRIVER.replace(
        "x[k].wrapping_add(y[k])",
        "(((x[k] as f32 + y[k] as f32).sqrt() * [11., 13., 17., 19.][k]) as u32)",
    );
    measure("float", &module, &driver);
}
