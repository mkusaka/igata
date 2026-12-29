# Upstream workload checks

Run these checks from the repository root. For local development select the
Ohm toolchain. CI selects stable Cargo. Linux GNU targets use mold through the
repository Cargo configuration.

```sh
export RUSTUP_TOOLCHAIN=ohm
bash scripts/workloads.sh
bash scripts/workloads.sh large
bash scripts/workloads.sh inflate
```

The script downloads each Wasm fixture to a temporary directory and verifies
its SHA-256 digest. Every URL includes a full revision. No third-party binary
is checked in or uploaded as a test artifact. To supply an offline mirror,
set `IGATA_WORKLOAD_DIR` to the directory containing the named inputs and
`IGATA_BIN` to an existing compiler. The script still checks the digests.
The generated projects are tested with Cargo's offline mode. The host needs
Bash, curl, sha256sum and Node.

## What passed locally

| Suite | Fixture | Coverage |
| --- | --- | --- |
| smoke | `coremark-minimal.wasm` | Matched Node's return value, virtual clock calls and digest of the full 128 KiB guest memory |
| smoke | `coremark.wasm` | WASI command completed and printed successful validation with list, matrix, state and final CRCs |
| smoke | `mal.wasm` | Ran three real Lisp REPL programs using standard input, including lexical scope and higher-order functions |
| smoke | `test-opt.wasm` | WASI command consumed arguments and input, ran constructors and printed Fibonacci output |
| inflate | `zlib.wasm` | Pinned zlib-streams decompression of a 24-byte Python zlib stream to 352 bytes, checking consumption, status and content |
| large | `mpy.wasm` | MicroPython scheduler interrupt state and Emscripten stack allocation and restoration |
| large | `qjs.wasm` | QuickJS null, undefined, integer, float and boolean tags and predicates, compared with Node |
| large | `graphviz.wasm` | Line intersections and red RGB to XYZ conversion on a module with 3,411 functions |
| large | `sqlite3.wasm` | SQLite version, keyword lookup and case-insensitive comparison with imported memory |
| large | `lua.wasm` | Imported Emscripten globals, table and memory, byte swapping and unaligned copy/fill |

The smoke fixtures come from [wasm3](https://github.com/wasm3/wasm3).
CoreMark uses a deterministic clock to keep validation repeatable. Its
synthetic execution rate is unsuitable for reporting benchmark performance.

The [zlib-streams](https://github.com/gildas-lormeau/zlib-streams) fixture passed with twelve generated crates. Both full WASI commands also passed after sharding.

The large fixtures come from [MicroPython](https://github.com/hd3a/micropython-wasm),
[QuickJS](https://github.com/fastschema/qjs),
[Graphviz](https://github.com/goccy/go-graphviz),
[SQLite](https://github.com/sqlite/sqlite-wasm) and
[Lua](https://github.com/wapm-packages/lua). They exercise selected exports
using repeated `--entry` flags. The complete modules are validated, while
the code generator can drop unreachable functions. Scope excludes general
Python, JavaScript, Lua and SQL evaluation and full graph rendering.

## Build experiments

The minimal and WASI CoreMark variants were each run locally. The larger
WASI commands passed in isolation after reducing compiler parallelism and
disabling incremental compilation. Single-crate builds were also killed
under concurrent memory pressure. The script now splits those commands
into eight Cargo crates, builds one at a time and disables debug info.
When using Ohm, the guest build uses its upstream-compatible default flags
with `-Zohm-defaults=no` to reduce parallel compiler work.

The Hugo QuickJS module translated with SIMD enabled, but reaching an
indirect call from its schema export retained roughly 36 MiB of Rust source.
The smaller FastSchema export set above runs without compiling the JavaScript
interpreter. An additional `micropython` lane translates the
[MicroPython WASI module](https://github.com/simonw/micropython-wasm)
with exception handling. Its test passes a small Python program through
the guest command line. MicroPython and CPython are separate implementations.
These checks leave CPython compatibility open.

## Building from upstream C sources

`bash scripts/workloads.sh sdk` is an opt-in lane for a trusted build host.
Install a WASI SDK, set `WASI_SDK_PATH`, and provide Git, a native C compiler,
Make and Tcl for SQLite amalgamation generation. The pinned recipes cover
zlib Adler-32, Lua object helpers and SQLite SQL completeness. These source
builds require the external toolchain and have not been verified locally.
Review each recipe and the [build trust boundary](build.md) before running.
