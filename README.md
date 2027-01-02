# Igata

Cast WebAssembly into a Rust crate. Igata generates checked native Rust source for a fixed Wasm module, with typed exports and a per-instance host. Build the generated project with stable Cargo. It needs the standard library and no Wasm engine, C toolchain or network access.

Igata is experimental. Test each guest against its original implementation before deployment. This project implements its own lowering, control flow, code generation and runtime. It uses wasmparser for decoding and validation and wat for text input.

## Try a guest

Install Rust via rustup and the native linker prerequisites for your
platform. On GNU/Linux, install mold before building Igata: the
repository's Cargo configuration selects it. Node.js is needed for
the differential tests, not this quickstart.

The ordinary CI selects Rust 1.101.0; the commands below recommend
that same version, without claiming it is the minimum supported Rust
version. Installing the toolchain and building the compiler can fetch
dependencies. The generated crate is built with Cargo offline.

```sh
rustup toolchain install 1.101.0 --profile minimal
cargo +1.101.0 build --locked
target/debug/igata inspect tests/guests/counter.wat
RUSTUP_TOOLCHAIN=1.101.0 target/debug/igata run tests/guests/counter.wat count 7
target/debug/igata compile tests/guests/counter.wat -o target/counter
cargo +1.101.0 build --offline --manifest-path target/counter/Cargo.toml
```

The `run` subcommand builds its guest with Cargo, so pass the same
Rustup toolchain for that command. If you already use the local Ohm
toolchain, substitute `+ohm` for `+1.101.0` in the Cargo commands
and `ohm` for the inline `RUSTUP_TOOLCHAIN` value. Neither option
requires changing your default toolchain.

The run command prints `[7]`. In a Rust application, add the generated directory as a path dependency named `igata-guest`.

```rust
use igata_guest::{Instance, Limits, Trap};

fn main() -> Result<(), Trap> {
    let limits = Limits { fuel: 1_000_000, ..Default::default() };
    let mut counter = Instance::new((), limits)?;
    assert_eq!(counter.export_count(7)?, 7);
    let checkpoint = counter.snapshot();
    assert_eq!(counter.export_count(5)?, 12);
    counter.restore(&checkpoint)?;
    assert_eq!(counter.invoke("count", &[1])?, vec![8]);
    Ok(())
}
```

## Command help and argument errors

The built executable shows the same help with no arguments, `help`,
`--help` or `-h`. The shorter `igata` commands below assume it is on
`PATH`. Help lists optional commands even in a default build:
a `(requires ...)` annotation identifies a required compiler feature,
and a listed command is not necessarily enabled in the current build.

`igata inspect INPUT` and `igata reflect INPUT [--esm]` require an input
argument. For `reflect`, pass `--esm` at most once, after the input.
A missing input argument or an unsupported or repeated `reflect` flag
returns exit status 1 and a diagnostic on stderr, with no command output
on stdout.

## Build and package a bundled recipe

To build the in-memory SQLite example, install Git, a host C toolchain,
Make and Tcl. Put `igata` on your PATH and set `WASI_SDK_PATH` to the
WASI SDK installation directory.

```sh
igata init --from https://github.com/sqlite/sqlite sqlite-memory
cd sqlite-memory
igata build
igata test --locked
igata package --locked
```

Initialization is offline. Review the generated recipe before building.
The build fetches the pinned revision and writes `igata.lock`. The two
locked commands check the recipe inputs and build output against that
file. Cargo verifies the standalone `.crate` archive locally.

`init --from` also supports [Lua](https://github.com/lua/lua) for selected object helpers and [zlib](https://github.com/madler/zlib) for Adler-32. All three URLs accept an optional `.git` suffix. See the [recipe guide](docs/build.md) for toolchain details and custom recipes.

## Choose an interface

| Task | Command or API |
|---|---|
| Build C, C++ or Wasm with a recipe | `igata test recipes/add/igata.toml` |
| Keep selected exports and their dependencies | `igata compile guest.wasm --entry parse --entry reset` |
| Bound the translation workers and split large builds | `igata compile guest.wasm --jobs 4 --split 64 --split-crates 8` |
| Tune downstream release builds | `--profile fast-build`, `balanced`, `speed` or `size` |
| Map Wasm byte ranges to emitted functions | `--debug-map` writes `functions.json` |
| Record and consume call counts | `igata run guest.wasm --profile-funcs counts.txt`, then `igata compile guest.wasm --hot-funcs counts.txt` |
| Build a vector guest with optional SSE2 or NEON | `cargo build --release --features native-simd --manifest-path guest/Cargo.toml` |
| Benchmark a single export | `igata bench tests/guests/counter.wat count 1 --iterations 1000` |
| Select a [draft binary encoding](docs/proposals.md#opt-in-binary-drafts) | `igata compile names.wasm --binary-draft stringref` |
| Build the [GoogleSQL CLI and library](docs/large.md#build-a-local-googlesql-cli-and-library) | `bash scripts/googlesql.sh --output target/sql` |
| Execute [transactional SQL](docs/large.md#in-memory-ddl-dml-and-transactions) | `target/sql/target/debug/igata-googlesql --execute 'CREATE TABLE t AS SELECT 7 AS n' 'SELECT n FROM t'` |
| Exercise [asynchronous and GC components](docs/components.md#gc-canonical-abi) | `cargo test --locked --features wit --test component` |
| Translate from a build tool | `igata::compile` or `igata::generate` |
| Bind host imports | Implement `Host` or pass `wasi::Wasi::default()` |
| Call an arbitrary export | `invoke` with raw scalar bits, or `invoke128` for vector signatures |

## Execution model

Each fresh core instance allocates its own memories and tables, including imports. The host initializes imported globals. Imports receive guest bytes and the requested module and symbol names. Workers, forks and snapshots preserve the identity of [shared memories and declared shared entities](docs/threads.md). Restoring a snapshot cannot undo writes to shared state.

The default host rejects function calls. The WASI host exposes a capability-based subset of Preview 1. Give it only the data and directories required by the workload. The embedding application trusts its own host implementation. Treat recipes as executable build scripts. Run compilation and untrusted workloads under OS resource limits. An in-process sandbox cannot enforce a hard process memory quota.

## Development and status

- [Implementation status and evidence](docs/progress.md)
- [Proposal matrix, input formats and limitations](docs/proposals.md)
- [Optimization audit against wasm2rs, wasm2c and Binaryen](docs/optimization-audit.md)
- [JS string, text encoding and primitive builtins](docs/strings.md)
- [GoogleSQL query library and CLI](docs/large.md)
- [Full guest execution](docs/large.md)
- [Threads and atomics](docs/threads.md)
- [Components, WIT and WASI Preview 2](docs/components.md)
- [AOT performance comparison](docs/aot.md)
- [Recipe source drift](docs/build-monitor.md)
- [Architecture and decisions](docs/architecture.md)
- [Roadmap and acceptance criteria](docs/roadmap.md)
- [Wasmtime differential testing](docs/differential.md)
- [Runtime, resource limits and verification](docs/runtime.md)
- [WASI and CLI execution](docs/wasi.md)
- [Recipes, bindings and maintenance](docs/build.md)
- [Output safety and incremental builds](docs/output.md)
- [Upstream workloads and coverage boundaries](docs/workloads.md)
- [Benchmark methodology and measurements](docs/performance.md)
- [Manual provenance workflow](docs/provenance.md)

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked -j1 -- --test-threads=1
bash scripts/spec.sh
bash scripts/workloads.sh
bash scripts/workloads.sh large
bash scripts/workloads.sh inflate
bash scripts/perf.sh balanced
```

The workload suites and the specification harness fetch pinned public fixtures. See the linked documents for offline inputs and additional prerequisites. MIT license. Check each guest's license before redistribution.
