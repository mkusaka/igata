//! Pinned single-thread wllama ABI. The model image is the only openable file.
use igata_guest::{Host, Instance, Limits, Trap, wasi::Wasi};

struct Model {
    image: Vec<u8>,
    offset: usize,
    out: Wasi,
}

fn word(buf: &[u8], at: usize) -> usize {
    u32::from_le_bytes(buf[at..at + 4].try_into().unwrap()) as usize
}

impl Host for Model {
    fn call(
        &mut self,
        module: &str,
        name: &str,
        a: &[u64],
        m: &mut [u8],
    ) -> Result<Vec<u64>, Trap> {
        assert_eq!(module, "a");
        let rc = match (name, a) {
            ("g", [_, p, ..]) => {
                let p = *p as usize;
                assert_eq!(&m[p..p + 10], b"tiny.gguf\0");
                self.offset = 0;
                3
            }
            ("e", [3, iov, n, ret]) => {
                let mut bytes = 0;
                for j in 0..*n as usize {
                    let v = *iov as usize + 8 * j;
                    let dst = word(m, v);
                    let size = word(m, v + 4).min(self.image.len().saturating_sub(self.offset));
                    if size == 0 {
                        // A zero-length leading iovec precedes the real file buffer.
                        continue;
                    }
                    m[dst..dst + size]
                        .copy_from_slice(&self.image[self.offset..self.offset + size]);
                    self.offset += size;
                    bytes += size;
                }
                let p = *ret as usize;
                m[p..p + 4].copy_from_slice(&(bytes as u32).to_le_bytes());
                0
            }
            ("r", [3, amount, origin, ret]) => {
                let base = match origin {
                    0 => 0,
                    1 => self.offset,
                    2 => self.image.len(),
                    _ => return Err(Trap::InvalidArguments),
                };
                self.offset = base
                    .checked_add_signed(*amount as i64 as isize)
                    .ok_or(Trap::InvalidArguments)?;
                let p = *ret as usize;
                m[p..p + 8].copy_from_slice(&(self.offset as u64).to_le_bytes());
                0
            }
            ("a", [3]) => 0,
            ("i", []) => 1_700_000_000_000f64.to_bits(),
            ("n", []) => 1 << 31,
            ("f", _) => u64::from((-25i32) as u32),
            _ => {
                let symbol = match name {
                    "c" => "environ_sizes_get",
                    "s" => "environ_get",
                    "t" => "clock_time_get",
                    "d" => "fd_write",
                    "l" => "random_get",
                    "h" => "proc_exit",
                    _ => panic!("unexpected model import {name}: {a:?}"),
                };
                return self.out.call("wasi_snapshot_preview1", symbol, a, m);
            }
        };
        Ok(vec![rc])
    }
}

// The action envelope is GLUE v1. Names are NUL terminated and the message
// has a fixed eight-byte type identifier followed by little-endian fields.
fn action(vm: &mut Instance<Model>, name: &str, id: &[u8; 8], args: &[u32]) -> Vec<u8> {
    let mut body = b"GLUE\x01\0\0\0".to_vec();
    body.extend_from_slice(id);
    for v in args {
        body.extend_from_slice(&v.to_le_bytes());
    }
    if name == "load" {
        body.splice(28..28, b"tiny.gguf".iter().copied());
    }
    let ptr = vm.export_x(body.len() as i32 + 32, 0).unwrap();
    assert!(ptr > 0 && name.len() < 32);
    let p = ptr as usize;
    vm.rt.memory[p..p + 32].fill(0);
    vm.rt.memory[p..p + name.len()].copy_from_slice(name.as_bytes());
    vm.rt.memory[p + 32..p + 32 + body.len()].copy_from_slice(&body);
    let result = vm.export_z(ptr, ptr + 32);
    let stderr = String::from_utf8_lossy(vm.host.out.stderr());
    let r = result.unwrap_or_else(|e| panic!("{name}: {e:?} {stderr}")) as usize;
    let response = &vm.rt.memory[r..r + 64];
    assert_eq!(&response[..8], b"GLUE\x01\0\0\0", "{name}: {stderr}");
    assert_eq!(&response[8..12], &id[..4], "{name}: {stderr}");
    assert_eq!(&response[12..16], b"_res");
    assert_eq!(
        (word(response, 16), word(response, 20)),
        (1, 1),
        "{name}: {stderr}"
    );
    response.to_owned()
}

#[test]
fn tiny_stories_greedy_decode() {
    let host = Model {
        image: std::fs::read(std::env::var_os("IGATA_MODEL").unwrap()).unwrap(),
        offset: 0,
        out: Wasi::builder()
            .clock(|_| Some(1_000_000))
            .random(|buf| {
                buf.fill(42);
                true
            })
            .build(),
    };
    let mut vm = Instance::new(
        host,
        Limits {
            max_pages: 2048,
            max_call_depth: 4096,
            fuel: 20_000_000_000,
            ..Default::default()
        },
    )
    .unwrap();
    vm.export_w().unwrap();
    let start = vm.export_y().unwrap() as usize;
    assert_eq!(&vm.rt.memory[start..start + 16], br#"{"success":true}"#);
    let mut load = vec![
        9, 1, 9, 1, 0, 1, 0, 1, 0, 2, 0, 2, 42, 2, 64, 2, 1, 0, 0, 2, 16, 2, 1,
    ];
    load.extend([0; 13]);
    let info = action(&mut vm, "load", b"load_req", &load);
    assert_eq!(word(&info, 28), 64);
    assert_eq!(word(&info, 52), 512);
    let mut token = 1;
    // Greedy top tokens from the original Wasm run in Node/V8.
    for (i, expected) in [403, 407, 261, 378].into_iter().enumerate() {
        let decode = action(&mut vm, "decode", b"deco_req", &[7, 1, token, 1, 0]);
        assert_eq!(word(&decode, 36), i + 1);
        let logits = action(&mut vm, "get_logits", b"glog_req", &[2, 3]);
        assert_eq!(word(&logits, 28), 3);
        token = word(&logits, 32) as u32;
        assert_eq!(token, expected);
        let probs = [52, 56, 60].map(|p| f32::from_bits(word(&logits, p) as u32));
        assert!(probs[0] <= 1.0 && probs[0] >= probs[1] && probs[1] >= probs[2] && probs[2] >= 0.);
    }
}
