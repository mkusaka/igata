//! Workload-local adapter for the pinned CPython WASI command.
use igata_guest::{Instance, Limits, Trap};

const PAGE_BYTES: usize = 65_536;
const MAX_WASM32_PAGES: u32 = 65_536;
const EVAL_DRIVER: &str = "import sys\nprint(repr(eval(sys.stdin.read(), {'__builtins__': {'sum': sum, 'range': range}})))";

pub struct Python {
    limits: Limits,
}

pub struct PythonBuilder {
    bytes: usize,
    fuel: u64,
}

impl Python {
    pub fn sandboxed() -> PythonBuilder {
        PythonBuilder {
            bytes: 128 * 1024 * 1024,
            fuel: 10_000_000_000,
        }
    }

    /// Evaluate one expression in a fresh guest and return its textual repr.
    pub fn eval(&self, expression: &str) -> Result<String, String> {
        let host = super::host(EVAL_DRIVER, expression.as_bytes());
        let mut guest = Instance::new(host, self.limits.clone())
            .map_err(|trap| format!("CPython initialization failed: {trap:?}"))?;
        let result = guest.invoke("_start", &[]);
        if !matches!(result, Ok(_) | Err(Trap::Exit(0))) || !guest.host.stderr().is_empty() {
            return Err(format!(
                "CPython evaluation failed: {result:?}: {}",
                String::from_utf8_lossy(guest.host.stderr())
            ));
        }
        let stdout = std::str::from_utf8(guest.host.stdout())
            .map_err(|_| "CPython returned invalid UTF-8")?;
        stdout
            .strip_suffix('\n')
            .map(str::to_owned)
            .ok_or_else(|| "CPython returned no complete result".to_owned())
    }
}

impl PythonBuilder {
    /// Set a ceiling on guest linear memory, rounding down to whole pages.
    pub fn memory_limit(mut self, bytes: usize) -> Self {
        self.bytes = bytes;
        self
    }

    pub fn fuel(mut self, fuel: u64) -> Self {
        self.fuel = fuel;
        self
    }

    pub fn build(self) -> Result<Python, String> {
        let pages = u32::try_from(self.bytes / PAGE_BYTES)
            .ok()
            .filter(|&pages| (1..=MAX_WASM32_PAGES).contains(&pages))
            .ok_or("memory limit must contain between 1 and 65536 Wasm pages")?;
        Ok(Python {
            limits: Limits {
                max_pages: pages,
                max_call_depth: 4096,
                fuel: self.fuel,
                ..Limits::default()
            },
        })
    }
}

#[test]
fn rejects_memory_below_one_page() {
    assert!(
        Python::sandboxed()
            .memory_limit(PAGE_BYTES - 1)
            .build()
            .is_err()
    );
}
