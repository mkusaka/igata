# Large guest verification

Each script uses the same compiler, a pinned binary or source archive with
a SHA-256 digest, and a generated guest built with offline Cargo. Temporary
guest code, standard library sources and upstream test fixtures stay outside
the repository. Run these commands from the checkout after installing
Rust, mold on GNU/Linux, curl, unzip, sha256sum, Node.js and Python 3 with
the standard sqlite3 module.

```sh
export RUSTUP_TOOLCHAIN=ohm
bash scripts/cpython.sh
bash scripts/googlesql.sh
bash scripts/graphviz.sh
bash scripts/workloads.sh database
```

The first three scripts default to one downstream build job. Set
`IGATA_LARGE_JOBS=2` on a machine with enough memory. The Ohm builds select
one rustc worker and disable MIR optimizations for these large debug
builds. CI uses upstream Cargo. These runs verify correctness. They do
not measure optimized guest throughput.

## CPython with the standard library

The [CPython 3.15.3 build](https://github.com/brettcannon/cpython-wasi-build/releases/tag/v3.15.3)
uses WASI SDK 33. For offline testing set `IGATA_CPYTHON_ZIP` to the original
`python-3.15.3-wasi_sdk-33.zip` archive. Igata translates the Python command
and its dependencies from a 10,710-function module. The command executes
[program.py](../scripts/workloads/program.py) with site imports and bytecode
cache writes disabled. The guest sees a private read-only standard library
subset with the encoding modules and the Python sources needed by json.
The program verifies the interpreter identity and version, arbitrary precision
factorial, generator expressions, exceptions from invalid JSON and iteration
over a user-defined class. The harness checks the complete JSON output, exit
status and empty stderr.

The generated Rust interpreter [passed on InstaBox](https://github.com/mkusaka/igata/actions/runs/52591317105/job/162733477881).
The 256 code groups and harness built in 3 minutes 25 seconds. The debug
test took 25.51 seconds and produced the expected JSON with no stderr.

The original guest ran under V8. A separate preflight ran it under Wasmtime
with Igata's WASI host and produced the same result. This exposed a file
rights issue. The WASI C library requests the parent directory's combined
rights before knowing the type of a file descriptor. Igata verifies the
complete request against the parent capability and then intersects the
rights with the operations available on the actual object. Tests verify
that a directory has no file read right, a file has no path operations,
and neither request can add write permission.

## GoogleSQL parser, formatter and semantic analyzer

The [v0.5.0 guest](https://github.com/goccy/googlesql-wasm/releases/tag/v0.5.0)
uses the wasmify protobuf ABI. The test calls reactor initialization, creates
parser options, formats SQL, parses statements, checks the returned AST node
kind and releases parser output before options. Three queries cover a literal,
a projection with a filter, and an aggregate with GROUP BY. A malformed
query in the middle must yield a syntax error from both interfaces.
The subsequent valid statement tests recovery. The formatter output is
compared byte for byte with the reference from V8.

This binding only handles the single-byte lengths and field tags in these
fixtures. Method numbers and the AST enumeration are specific to the pinned
release.

The semantic test constructs AnalyzerOptions, a TypeFactory and an empty
SimpleCatalog. It verifies the resolved query node for integer and string
literals, the unknown-table error and its exact source position, and a
successful analysis after that error. It then releases the catalog before
the type factory. V8 produced the expected resolved node kind 39. The
analyzer's default timezone requires the Los Angeles zoneinfo record. The
script verifies the [tzdata 2025.2](https://pypi.org/project/tzdata/2025.2/)
wheel and extracts only that data file. No package is installed. A private
read-only mount supplies the record. No table storage or query execution
engine is involved. Supply `googlesql.wasm` and `tzdata.whl` under
`IGATA_WORKLOAD_DIR` for offline testing.

The expression cases use AnalyzeExpression and read typed values from
ResolvedLiteral. They check integer, string, Boolean and leap-day date
conversions, a typed NULL from SAFE_CAST, an invalid DATE diagnostic, and
a failed regular cast that remains a ResolvedCast. Wasmtime with the
Igata WASI host supplied the reference bytes. The public binding has no
PreparedExpression or PreparedQuery API. ConstantEvaluator wraps a host
callback. These cases only exercise the analyzer's own constant folding.

## Graphviz layout and rendering

The pinned [Graphviz guest](https://github.com/goccy/go-graphviz/tree/76e04975df88d41930377420c9a3170ef0031379)
reports Graphviz 12.1.2. The experiment installs the DOT layout and core
output plugins directly from its static descriptors. V8 checks the descriptor
addresses and generates fresh SVG reference bytes for a directed chain,
a cycle with escaped label text, and an undirected clustered graph.
The Rust harness parses each DOT input, computes the layout, renders to a
guest buffer and checks every byte. It then frees the rendering, layout,
graph, context and inputs. The V8 outputs measured 1,817, 1,779 and 1,883
bytes on the development host. All three SVG files matched byte for byte
on the generated Rust guest with Ohm and mold. Supply `graphviz.wasm` in `IGATA_WORKLOAD_DIR`
for offline testing.

## SQLite upstream checks

The database lane preserves the [transaction and recovery tests](../scripts/workloads/database.rs).
It also reads these two upstream test files without running a Tcl interpreter.

- [SQLite select1.test](https://github.com/sqlite/sqlite/blob/3cd92ce875fd4e5601e535c35fef33494a6684e3/test/select1.test).
  The adapter extracts the exact literal SQL and expected values in section
  `select1-1`. It replays four setup statements and 20 assertions, including
  three expected error messages, aliases, multiple columns, text, floating
  point values and joins.
- [SQLLogicTest select1.test](https://github.com/duckdb/sqllogictest/blob/42dfb23fd8476aa2c04a0fa1cdf15114ac83320b/test/select1.test).
  All 31 setup statements and 1,000 ordered integer queries are selected.
  The preparation step uses Python's sqlite3 to expand the expected output.
  Every row must agree with the upstream literal results or historical MD5
  test checksum before the guest runs. The Rust test compares the guest's
  78,819 values directly with the expanded expectations. The input fixture
  itself is verified with SHA-256.

For offline runs put the two files in `IGATA_SQLITE_CASES` as `select1.test`
and `logic.test` respectively. Supply the matching `sqlite3.wasm` in
`IGATA_WORKLOAD_DIR`. The extraction code intentionally accepts only these
two fixture formats. It does not implement general Tcl or SQLLogicTest.
The generated guest passed the three database tests locally in 33.92
seconds with Ohm and mold, including all 1,000 SQLLogicTest queries.

## Sharding experiment

A single CPython crate group containing 2,454,389 bytes of generated
function source exhausted memory locally, even with one rustc worker.
The largest GoogleSQL function alone produced 9,089,396 bytes. Splitting
a function into Rust helpers within one package still leaves that package
responsible for compiling all of them.

With multiple code crates enabled, very large functions now emit a dispatcher
in the root crate and distribute their basic-block helpers among the
independent groups. The compiler schedules the longest source files first,
placing each on the lightest group so far. Deterministic tie breaking keeps
worker scheduling out of the generated files. The following sizes count
the Rust body files included in one code group. They exclude the dispatcher,
shared runtime, static data and manifests.

| Guest | Previous largest group | New smallest group | New largest group |
|---|---:|---:|---:|
| CPython | 2,454,389 | 204,757 | 471,415 |
| GoogleSQL | 9,773,416 | 790,563 | 800,158 |

Both experiments used 256 groups. The CPython runs used 32 functions per
input batch. For GoogleSQL the second run also reduced the batch from 48
to 24 functions and added the AST accessor and cleanup exports.
These are source sizes, not measurements of peak process memory.
`cargo test --test sharding` exercises a single guest body across two
crates, direct calls, signed arithmetic, branches and a fuel trap.
