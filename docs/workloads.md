# Upstream workload checks

Run these checks from the repository root. For local development select the
Ohm toolchain. CI selects stable Cargo. Linux GNU targets use mold through the
repository Cargo configuration.

```sh
export RUSTUP_TOOLCHAIN=ohm
bash scripts/workloads.sh
bash scripts/workloads.sh large
bash scripts/workloads.sh inflate
bash scripts/workloads.sh micropython
bash scripts/workloads.sh javascript
bash scripts/workloads.sh database
```

The script downloads each Wasm fixture to a temporary directory and verifies
its SHA-256 digest. Every URL includes a full revision. No third-party binary
is checked in or uploaded as a test artifact. To supply an offline mirror,
set `IGATA_WORKLOAD_DIR` to the directory containing the named inputs and
`IGATA_BIN` to an existing compiler. The script still checks the digests.
The generated projects are tested with Cargo's offline mode. The host needs
Bash, curl, sha256sum and Node.

## libpng memory reader

With Git and WASI SDK 35 available, run
`WASI_SDK_PATH="$PWD/sdk" bash scripts/workloads.sh png`. The SDK suite
also runs this case. It fetches pinned revisions of libpng 1.6.59 and
zlib 1.3.1 into temporary directories and builds a WASI Preview 1 reactor.
The binary fixture mirror is unused for this source build.

The [reader](../scripts/workloads/png.c) uses libpng's classic API with a
bounded input callback. The [guest test](../scripts/workloads/png.rs)
supplies an eight-bit indexed image with all five row filters, two IDAT
chunks and palette transparency. It compares every RGBA byte twice on the
same instance, and checks signature and input-length rejection. The build
omits stdio, simplified APIs and setjmp recovery. Fatal errors inside
libpng can trap the guest. This fixture covers a single encoding and
does not run the full upstream suite.

## What passed locally

| Suite | Fixture | Coverage |
| --- | --- | --- |
| smoke | `coremark-minimal.wasm` | Matched Node's return value, virtual clock calls and digest of the full 128 KiB guest memory |
| smoke | `coremark.wasm` | WASI command completed and printed successful validation with list, matrix, state and final CRCs |
| smoke | `mal.wasm` | Ran three real Lisp REPL programs using standard input, including lexical scope and higher-order functions |
| smoke | `test-opt.wasm` | WASI command consumed arguments and input, ran constructors and printed Fibonacci output |
| micropython | `micropython.wasm` | Ran Python from a WASI command, raised and caught a ValueError, evaluated a generator and printed `14 3` |
| javascript | `qjs.wasm` | Full QuickJS runtime evaluated arithmetic, array reduction, exception handling and JSON parsing |
| database | `sqlite3.wasm` | In-memory SQLite transactions, rollback, prepared statements, ordered rows, signed 64-bit results and recovery from SQL errors |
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
the code generator can drop unreachable functions. The `large` suite alone
does not run interpreters or render graphs. Separate `micropython`,
`javascript` and `database` suites execute programs or queries.

The [database harness](../scripts/workloads/database.rs) opens an in-memory
database, creates a table and reads the sum of two rows. After a rollback
it verifies that only the original rows remain. It handles a duplicate
primary key, a missing table and an embedded NUL in the SQL, then reuses
the connection for a row count and a negative 64-bit integer. This tests
the pinned SQLite Wasm directly. The SDK recipe builds SQLite from C with
a separate adapter.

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
the guest command line. The module has 1,512 functions including imports.
MicroPython and CPython are separate implementations.
For CPython startup and standard library execution see the [large guest suite](large.md).

### Large function compilation

Splitting the MicroPython crate by function count alone left a large
interpreter loop in one Rust function. The local compiler was killed twice
while building the shard containing function 1010. Igata now partitions
functions larger than 768 operators into groups of basic blocks, aiming for
384 operators per group. Jumps within a group stay in the local loop.
A jump into another group returns the next program counter to a dispatcher
inside the same guest activation. The problematic shard then compiled in
about 11 seconds on the development host, and the full Python test passed.
This is a single build observation, with no speed guarantee across machines.

### Full QuickJS workload

`bash scripts/workloads.sh javascript` translates the same FastSchema module
as the value-tag check without filtering entry points. This builds all
reachable functions into Rust and initializes the runtime through its
exported C ABI. The test allocates NUL-terminated source buffers in the
guest, passes lengths separately, evaluates four initial expressions, checks for
JavaScript exceptions and releases the values and runtime. A reference
run using Node's WebAssembly implementation returned 42 for arithmetic,
10 for array reduction, 1 for a caught exception's message length and
123 for JSON field access. The translated Rust guest matched all four
results locally.

The checkpoint regression then captures a JavaScript closure after its
counter reaches 41. A branch calls the closure twice (42 + 43), frees
its JavaScript runtime and is dropped. Resuming the original checkpoint
must still yield 42 on its next call. Replaying both histories in fresh instances under
Node produced 41, 85 and 42. That
reference check only covers this program and its observed results.

The original module is 1,151,919 bytes and contains 1,315 functions,
including imports. An initial full translation generated 16,453,006 bytes
of Rust sources using `--split-crates 192`. The script uses a single Cargo
worker because compiling two of the largest groups concurrently exhausted
memory on the development host. Even with one worker, Ohm needed
`-Zmir-opt-level=0 -C codegen-units=1` on one large shard (group 90).
On a constrained Linux host using Ohm, try
`RUSTFLAGS="-C link-arg=-fuse-ld=mold -Zthreads=1 -Zmir-opt-level=0 -C codegen-units=1"`
for that suite. Stable CI uses its own compiler defaults.

## Building from upstream C sources

`bash scripts/workloads.sh sdk` is an opt-in lane for a trusted build host.
Install a WASI SDK, set `WASI_SDK_PATH`, and provide Git, a native C compiler,
Make and Tcl for SQLite amalgamation generation. The pinned recipes cover
zlib Adler-32, Lua object helpers and SQLite SQL completeness. These three source
builds passed [the SDK 35 CI job](https://github.com/mkusaka/igata/actions/runs/52559281643/job/162622073521)
after switching from the historical target spelling to `wasm32-wasip1`.
The local host lacked Clang and a WASI SDK. The separate SQLite owner
example uses a memory-only VFS and an explicit C shim. Its native adapter
passed an independent test against the system SQLite library.
Review each recipe and the [build trust boundary](build.md) before running.

## CPython data and identifier operations

Run `bash scripts/workloads.sh cpython`. The input is the 10,105,545-byte
CPython module from Pyodide 0.27.7. The archive and extracted module are
both pinned. Supply `cpython.wasm` for offline runs. The compiler scans
13,218 functions and keeps seven operations and their dependencies.
The harness checks alphabetic classification and uppercase conversion for
all ASCII values. It also checks decimal digits from three writing systems,
CJK numerals, fractions, Roman numerals, whitespace and identifier rules.
All 270 assertions passed on the generated crate.

The fixed memory and table bases and placeholder relocation globals are
only for these static database functions. All host calls fail closed.
This does not initialize the interpreter, load the standard library or
support the Pyodide JavaScript bridge. For execution of Python source see
the separate MicroPython check above.

## GoogleSQL allocation ABI

Run `bash scripts/workloads.sh googlesql` or supply `googlesql.wasm` in
the offline directory. The 16,440,445-byte v0.5.0 [GoogleSQL Wasm release](https://github.com/goccy/googlesql-wasm/releases/tag/v0.5.0)
contains 47,370 functions including 64 imports. The experiment selects
`wasm_alloc` and `wasm_free` before C++ initialization. It checks four
allocation sizes, address reuse against V8, disjoint live buffers and
release. These checks passed. No parsing, catalog or SQL execution is
exercised here.

The first build exhausted memory. Its generated tree contained 12,617
separate data files and 2,364 empty function fragments. Packing segments,
looping over static initializer records, reusing metadata for discarded
functions and omitting empty fragments reduced the root Rust file from
5,587,737 to 1,243,765 bytes in this experiment. The retry used two code
groups and one support crate. A fresh offline Ohm debug test build with
one worker, debug info disabled and mold finished in 6.32 seconds.
This observation excludes translation and applies only to the selected ABI.

## Extended execution

The selected exports above provide short regressions. The separate
[large guest suite](large.md) exercises complete interpreter startup,
SQL parsing and analysis, and SVG layout. See [Linux](linux.md),
[SpiderMonkey](spidermonkey.md) and [llama.cpp](llama.md) for experiments.

Run `WASI_SDK_PATH="$PWD/sdk" bash scripts/lua-suite.sh` for the Lua 5.4.7
interpreter and 19 unmodified upstream test scripts. Each script gets a
fresh instance. The port uses the suite's soft and portable modes and
exposes the C locale supported by this libc build. The locals test runs
tracegc.lua, whose finalizer prints dots to stderr. The harness accepts
only these progress bytes for this one case.
