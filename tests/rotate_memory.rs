use std::{fs, path::PathBuf, process::Command};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn overlapping_unaligned_rotations_preserve_other_memory() {
    let path = std::env::temp_dir().join(format!("igata-rotate-memory-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let dir = Scratch(path);
    let input = dir.0.join("rotate.wat");
    let out = dir.0.join("guest");
    let mut wat = String::from("(module (memory 1)");
    for width in [32, 64] {
        for op in ["rotl", "rotr"] {
            wat.push_str(&format!(
                r#"(func (export "{op}{width}") (param i32 i32 i{width})
                    local.get 1 local.get 0 i{width}.load align=1
                    local.get 2 i{width}.{op} i{width}.store align=1)"#
            ));
        }
    }
    wat.push(')');
    fs::write(&input, wat).unwrap();
    igata::compile(&input, &out).unwrap();
    fs::write(
        out.join("src/main.rs"),
        r#"
use igata_guest::{Instance, Limits, Trap};

// Map each source bit to a destination byte; never call a rotate or pack a word.
fn rotated(src: &[u8], count: u64, left: bool) -> [u8; 8] {
    let bits = src.len() * 8;
    let k = (count % bits as u64) as usize;
    let mut dst = [0; 8];
    for i in 0..bits {
        let j = (i + if left { k } else { bits - k }) % bits;
        dst[j / 8] |= ((src[i / 8] >> (i % 8)) & 1) << (j % 8);
    }
    dst
}

fn main() {
    let mut vm = Instance::new((), Limits::default()).unwrap();
    let len = vm.rt.memory.len();
    assert_eq!(len, 65536);
    let seed: Vec<u8> = (0..len).map(|i| ((i * 71 + 29) ^ (i >> 3)) as u8).collect();
    for (name, n, left) in [
        ("rotl32", 4usize, true), ("rotr32", 4, false),
        ("rotl64", 8, true), ("rotr64", 8, false),
    ] {
        let w = (8 * n) as u64;
        let (high, max) = if n == 4 { (0x8000_0001, u32::MAX as u64) } else { (0x1_0000_0001, u64::MAX) };
        for (src, dst) in [(17usize, 18usize), (18, 17)] {
            for count in [0, 1, w - 1, w, w + 1, high, max] {
                vm.rt.memory[..].copy_from_slice(&seed);
                let value = rotated(&seed[src..src + n], count, left);
                let mut expected = seed.clone();
                expected[dst..dst + n].copy_from_slice(&value[..n]);
                assert!(vm.invoke(name, &[src as u64, dst as u64, count]).unwrap().is_empty());
                assert!(vm.rt.memory[..] == expected[..], "{name} {src}->{dst} count={count}");
            }
        }
        // First failing access is one byte out of bounds. Neither operation may write.
        for (src, dst) in [(len - n + 1, 17usize), (17, len - n + 1)] {
            let mut trap_vm = Instance::new((), Limits::default()).unwrap();
            trap_vm.rt.memory[..].copy_from_slice(&seed);
            assert_eq!(trap_vm.invoke(name, &[src as u64, dst as u64, 1]), Err(Trap::MemoryOutOfBounds));
            assert!(trap_vm.rt.memory[..] == seed[..], "{name} trap {src}->{dst}");
        }
    }
}
"#,
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1"])
            .current_dir(&out)
            .status()
            .unwrap()
            .success()
    );
}
