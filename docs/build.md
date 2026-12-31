# From source to a Rust package

Use `igata init sample` to write a small freestanding C library and a recipe.
Run `igata test sample/igata.toml` to compile it and test the guest crate.
The included recipes have Rust integration tests in addition to the generated
library. Try them with these commands.

```sh
igata test recipes/wat/igata.toml --locked
igata test recipes/add/igata.toml
igata test recipes/handles/igata.toml
igata package recipes/add/igata.toml --locked
```

WAT needs no guest toolchain. The C and C++ examples need Clang with the
WebAssembly backend and wasm-ld. Select compilers with `IGATA_CC` and
`IGATA_CXX`, or set `WASI_SDK_PATH` to a WASI SDK root. The build host needs
Git for remote sources and `sha256sum` (macOS uses `shasum -a 256`).
Generated crates use only the standard library.

**Trust boundary.** Recipes and upstream build scripts execute on the build
host with its privileges and environment. Review them before use, isolate
builds, and withhold credentials from the builder. The guest limits apply
when invoking the generated WASM exports. Arbitrary tests and build scripts
are outside those limits. Review licensing and generated files before
distributing a package.

## Initializing from an upstream URL

In an empty directory, select the bundled in-memory SQLite recipe.

```sh
igata init --from https://github.com/sqlite/sqlite
igata build
igata test --locked
igata package --locked
```

Initialization writes the recipe, adapter, Rust API and smoke test offline.
Review the files before building. The build fetches the pinned revision
and requires a host C compiler, Make, the SQLite build prerequisites
and a WASI SDK.
For a separate destination, append a directory name to `init`.

The other supported URLs are `https://github.com/lua/lua` for selected
object helpers and `https://github.com/madler/zlib` for Adler-32. Each URL
also accepts a trailing `.git`. Unknown URLs fail before creating files.
Use a custom recipe for other projects.

## Recipe format

Every command except `init` accepts a recipe path (default `igata.toml`).
Relative paths are resolved from that recipe's directory. Output goes to
`target/igata/<package>/` beside the recipe. Each package needs a distinct
directory or name. Use fresh build directories in CI to avoid stale products.

| Section | Fields |
| --- | --- |
| `package` | Cargo `name`, `version`, SPDX `license`, optional Cargo `description`, optional `notices` copied from the source tree |
| `source` | Optional public HTTPS `git` and 40-hex `rev`. `sha256` maps relative file names to expected digests |
| `build` | `system`, `files`, `exports`, `flags`, optional numeric Clang `tool_version`, `steps`, `artifact` |
| `build` tests | `rust_tests` copies recipe-relative integration tests. `tests` and `benches` are command arrays run in the source directory |
| `build` adapters | `support_files` locks extra recipe-relative sources. `rust_api` adds a recipe-local Rust module as `crate::api` |
| `bindings` | `headers`, allowlist `include` (exact name or trailing star), `flags`, `nullable`, `errors`, `resources`, and `methods` |
| `codegen` | Optional `entry` export names, `jobs`, `split`, `split_crates`, `profile`. Packaging emits a standalone crate |

The `clang` and `clang++` backends select wasm32-wasip1 with `WASI_SDK_PATH`
and use the legacy wasm32-wasi spelling for older system Clang installations. Use `-nostdlib` for freestanding code or
`-mexec-model=reactor` with a suitable SDK. Include the necessary preprocessor
options in both build and binding flags. The `wat` and `wasm` backends read
`artifact` directly.

Other build systems use explicit command arrays, including CMake, Make,
Autotools, Meson, Ninja, Bazel and Cargo. Each step executes directly with
no implicit shell. Commands receive `CC`, `CXX`, `IGATA_RECIPE`, `IGATA_WORK`,
`IGATA_CRATE`, `IGATA_WASM`, and `SOURCE_DATE_EPOCH=0`. The final command must
produce the file at `IGATA_WASM` or set a source-relative `artifact` in TOML.
For example, a Rust project with an installed WASI target can use

```toml
[build]
system = "cargo"
steps = [["cargo", "build", "--release", "--locked", "--target", "wasm32-wasip1"]]
artifact = "target/wasm32-wasip1/release/example.wasm"
```

### Pinned Cargo and custom examples

Two small self-contained examples cover the explicit command-array backends:
`recipes/cargo` builds a no-std Rust cdylib for `wasm32-unknown-unknown`,
and `recipes/custom` compiles a freestanding C guest to `IGATA_WASM`.
Both recipes hash their complete source inputs and smoke tests, include an
Igata lock, and check the pinned tool version before executing the build.
Use Rust/Cargo 1.101.0 and the `wasm32-unknown-unknown` target; the custom
example requires WASI SDK 35.0 (`clang 23.1.6-wasi-sdk`, exact LLVM revision
checked in its script) via `WASI_SDK_PATH`. Run in a reviewed Linux x86-64
build environment, with credentials withheld and existing tools available:

```sh
igata build recipes/cargo/igata.toml --locked
igata test recipes/cargo/igata.toml --locked
igata package recipes/cargo/igata.toml --locked
igata build recipes/custom/igata.toml --locked
igata test recipes/custom/igata.toml --locked
igata package recipes/custom/igata.toml --locked
```

Local source build followed by locked generated Rust tests and offline
package creation/verification succeeded for each example on compiler
SHA-256 `990e4056f05793ef3b8227ad0c1df4524c15fb3b6e7f996ac19009503e7b07de`
(the fused i32 memory source revision): one test per crate with 12 actual
export invocations each. Both generated standalone crates included the
locked Wasm/API digest, Cargo lock, CycloneDX SBOM, license notice and
integration test; package verification compiled each independently. The full [local recipe receipt](recipe-evidence/cargo-custom.json) records source, lock,
package, SBOM, command and log hashes. The
Cargo guest digest is
`8cbd51e56e7ca8ecc194728b15642a14698a902976ce65bb43ea90a11dd59cea`,
and the custom guest digest is
`ac43803c7b161160b36df6995ee52ccf2b89f59df69bcbc4a459299fc773c950`.
The initial custom tool-version check failed on the SDK's actual version
suffix; correcting the check to the exact SDK and LLVM revision and
updating the recipe input hash preceded the successful replay. This is
local pinned-fixture evidence, not a hosted or cross-platform reproducibility
claim, nor coverage of every Cargo/custom project.

### Locked direct C/C++ and Make examples

The original direct C and C++ recipes, `recipes/add` and `recipes/handles`,
now lock all source/header/smoke inputs explicitly, and include the generated
Igata lock for the pinned WASI SDK 35.0 result. The default unlocked example
commands remain portable; use the same SDK for `--locked` replay. The
`recipes/make` example uses an explicit Make command array, checks exact GNU
Make 4.4.1 and WASI SDK/LLVM revision, and compiles a tiny C guest. Its lock
and source pin are checked before the normal emitted Cargo crate is tested.
Run the same three source-build, test and package stages for each recipe:

```sh
igata build recipes/add/igata.toml --locked
igata test recipes/add/igata.toml --locked
igata package recipes/add/igata.toml --locked
igata build recipes/handles/igata.toml --locked
igata test recipes/handles/igata.toml --locked
igata package recipes/handles/igata.toml --locked
igata build recipes/make/igata.toml --locked
igata test recipes/make/igata.toml --locked
igata package recipes/make/igata.toml --locked
```

Local pinned source build, locked Rust test and offline package verification
all succeeded for each fixture (one integration test each; direct C scalar
and status mapping, C++ typed opaque handle lifetime and destructor, and
12 Make-compiled guest export calls). The two direct binding packages
contain 17 verified package files, the Make package 16; their locked Wasm and
API digests, SBOM, Cargo lock, binding source where applicable, license
notices and test source were checked inside the actual crate archives.
See [complete local recipe receipt](recipe-evidence/clang-make.json).
General projects, remaining build backends and cross-platform reproductions
remain distinct acceptance gates.

### Locked CMake, Ninja and Meson examples

The [`cmake`](../recipes/cmake), [`ninja`](../recipes/ninja), and
[`meson`](../recipes/meson) examples use genuine pinned build systems with
explicit command arrays, local source digests, fixed tool versions and
WASI SDK 35.0. CMake uses a cross toolchain and Ninja generator, Ninja uses
its checked build file directly, and Meson writes its cross configuration
under the ignored `target` directory, never the tracked source tree. Use
CMake 3.31.6, Ninja 1.13.2, Meson 1.13.1 (Python 3.12), and the checked
SDK/LLVM revision. The [receipt](recipe-evidence/cmake-ninja-meson.json)
pins the actual official Debian CMake/dependency packages, Ninja ZIP and
Meson wheel by SHA-256 and records the isolated tool installation.

```sh
for recipe in cmake ninja meson; do
    igata build "recipes/$recipe/igata.toml" --locked
    igata test "recipes/$recipe/igata.toml" --locked
    igata package "recipes/$recipe/igata.toml" --locked
done
```

All three source builds, locked actual generated Rust integration tests
(12 export invocations each) and offline package creation/verification
passed locally on Linux x86-64 using the exact default-denied socket ABI
compiler. Each resulting 16-file crate archive contained matching Igata and
Cargo locks, API digest, CycloneDX SBOM, license and actual test source.
This is pinned-fixture evidence; other versions, build flags, platforms
and applications still require separate verification.

### Scoped Autotools and Bazel Hosted verification

The two remaining independent examples use actual build-system source:
`recipes/autotools` has `configure.ac`, `Makefile.am` and a private target
working tree; `recipes/bazel` has a fixed local `genrule`, checked SDK
compiler, disabled ambient rc files, no declared external repositories,
and repository downloads disabled. The source and reviewed build scripts
are hashed at the recipe boundary. Neither fixture had a pre-computed lock: the first actual Hosted build must create it. Autotools now has the exact lock returned by the successful first run and a second fresh Hosted locked build with byte-identical Wasm, API, SBOM, Cargo lock and crate package. Bazel now has the exact lock generated by its successful fourth Hosted attempt; a fresh committed-lock build also reproduced the complete package byte-for-byte. `igata test --locked`
and `igata package --locked` must then succeed on that very lock before a
receipt is accepted. Preserve the exact emitted lock and re-run from a
committed lock on a fresh runner; do not claim a generated lock is already
an independent reproduction.

The scoped [Hosted workflow](../.github/workflows/recipe-toolchains.yml)
uses independent jobs for these two toolchains, pinned Rust/Cargo 1.101.0
and WASI SDK 35.0. The reviewed [tool setup](../scripts/recipe-toolchains.sh)
fetches the official GNU M4 1.4.19, Autoconf 2.72 and Automake 1.17 source
archives (SHA-256 pins cross-checked from official Debian source metadata;
the metadata signature itself is not independently verified), or the
Bazel 7.6.1 embedded-JDK binary with its official checksum. It verifies each
archive before extracting/installing in a runner-local prefix, checks the
explicit version pins and avoids global installs of these tools. The host
runner and compiler prerequisites are still a separate build-environment
boundary, not a fully pinned build image.

The first [Autotools Hosted job](https://github.com/mkusaka/igata/actions/runs/52989426222/job/164067999401) actually built the source, then passed the locked generated Rust test (one integration test, 12 export calls) and offline crate package verification (16 exact archive members). Its [first-run receipt](recipe-evidence/autotools-first-hosted.json) was retrieved directly from the successful job log, the artifact metadata was independently checked, and the returned exact lock bytes committed. The [second fresh locked Hosted job](https://github.com/mkusaka/igata/actions/runs/52990272804/job/164070809344) reproduced the entire package SHA-256, source and both locks and passed actual test/package again: [locked reproduction receipt](recipe-evidence/autotools-locked-hosted.json). The first [Bazel job](https://github.com/mkusaka/igata/actions/runs/52989426222/job/164067998957) verified official SDK and Bazel binary digests, but the version probe failed before fixture build (`--version` cannot follow startup options in that invocation). The [failure receipt](recipe-evidence/bazel-first-hosted-failure.json) retains exit 2; the direct client version probe is corrected without changing the reviewed rc-disabled/no-download build. The [second Bazel failure](recipe-evidence/bazel-local-repository-failure.json) was distinct: the corrected version probe succeeded, but `--nofetch` prevented initialization of the embedded local `@@bazel_tools` repository before the actual source build. The narrowly corrected bootstrap allows local repository materialization while always disabling repository downloads and ambient rc files, with no declared external repositories and only a local compiler action; locked test and package must use `--nofetch` cache replay, checked by the receipt gate. Any attempted repository download still fails. In the [third Hosted attempt](https://github.com/mkusaka/igata/actions/runs/52990942582/job/164073122723), local bootstrap proceeded to locked nofetch replay and Bazel reported successful target analysis/build. The recipe then failed copying the generated Wasm to the output (`Permission denied`), before actual generated Rust tests/package. See the [distinct Bazel copy failure receipt](recipe-evidence/bazel-copy-failure.json). The correction replaces just the recipe-owned generated guest via a fresh writable regular temporary file and atomic rename, with all no-download/rc/nofetch gates unchanged. The [fourth Bazel Hosted job](https://github.com/mkusaka/igata/actions/runs/52991778121/job/164075888184) passed the actual source build, locked nofetch generated Rust integration test (12 export calls) and offline package verification (16 exact package members). See the [first success receipt](recipe-evidence/bazel-first-hosted.json). The exact generated lock bytes are now committed from the actual log, and the [fifth fresh committed-lock Hosted job](https://github.com/mkusaka/igata/actions/runs/52992335149/job/164077798828) reproduced the exact compiler, source, Wasm, API, SBOM, both locks, package members and complete package SHA-256. All build/test/package exits were zero again, with 12 actual export calls and strict nofetch replay. See the [locked reproduction receipt](recipe-evidence/bazel-locked-hosted.json). All prescribed build-system classes now have scoped source-to-crate fixture evidence (C/C++, Make, Cargo, custom, CMake, Ninja, Meson, Autotools and Bazel), not general projects, versions or cross-platform reproducibility. The receipt parser checks the actual package files and specifically
named integration test; a lock or artifact alone is not test success. Local
parser controls on the known CMake result checked a real positive and rejected
wrong-test and altered-lock copies. They are not Autotools/Bazel execution
evidence. A failed/aborted run, tool install, fixture generation or a missing
receipt must never count as actual source-to-crate acceptance.

## Bindings

The generator walks the Clang JSON AST, removes source locations and emits
`api.json` and `src/bindings.rs`. Use ordinary C linkage for C++ exports.
For a shim beside a recipe with a separate upstream checkout, set
`bindings.recipe_relative = true` to resolve the headers beside the recipe.
Unsupported signatures remain metadata. Never infer ownership from pointer
types alone.

* Scalar wrappers use `call_<name>` and convert integer and float bit patterns.
* `GuestPtr` holds a wasm32 offset. Its byte-slice, C string and write helpers
  check the current memory bounds. The caller tracks instance identity,
  allocation lifetime, nullability, and ownership. Function pointer slots
  must be treated as table indices.
* `nullable` converts a zero pointer return to `None`. `errors` interprets
  nonzero signed status returns as `Error::Status`.
* `resources = { acquire = "release" }` generates `Handle_acquire` for a
  nullable constructor paired with a one-pointer destructor. Constructor
  arguments are passed through to `Handle_acquire::new`.
  The guard exclusively borrows the VM and attempts release on drop. A
  destructor trap cannot be reported from drop.
* `methods = { acquire = ["get_value", "increment"] }` forwards the owned
  guest pointer to each named C method. The generated methods take a
  mutable borrow of the handle and accept the remaining typed arguments.
* A qualified pattern such as `sample::*` captures declarations from a C++
  namespace. The API snapshot records class tags, explicit constructors,
  destructors, member signatures, access modifiers and enum declarations.
  See [the handle recipe](../recipes/handles/igata.toml) and its
  [freestanding C++ shim](../recipes/handles/handle.cpp).
* The snapshot distinguishes overloaded C++ functions by their Clang
  function type, including mangled functions in the global namespace.
  When upgrading a baseline with such functions, review the new keys
  before refreshing `api.json` and the recipe lock. Ordinary C linkage
  retains the original keys.
* For fixed enums, the snapshot records the underlying type reported by
  Clang, resolving aliases when available. It also records scoped enums.
  Anonymous types keep surrounding qualifiers and pointer syntax when
  Clang's source location can be removed unambiguously. Other location
  spellings remain opaque. Review these changes when updating an existing
  baseline. Anonymous types require a named shim for generated calls.
  For enumerators with an implicit cast around a constant expression,
  `initializer_value` is the integer before conversion. The final value
  can differ, for example when converting a negative number to unsigned.
* Record snapshots include named and unnamed bit fields, explicit packing
  attributes and numeric alignments available in Clang's JSON AST.
  A null width or alignment means that Clang supplied no numeric constant.
  The AST can indicate a maximum field alignment without giving its value,
  so changing `#pragma pack(1)` to `#pragma pack(2)` can go undetected.
  Use a target-specific layout test for offsets and sizes.
* Field and parameter snapshots retain the declared spelling and include
  the underlying type when Clang reports a different one. For function
  returns, the extractor tracks previously declared aliases in the same
  scope and explicitly global names. This can expose a change to a typedef
  even when the include filter excludes its declaration. Compound return
  types and aliases from other scopes can remain unresolved.
* Variadic calls, native C++ ABI methods and by-value aggregates require
  explicit C shims. Record and enum members are exposed as metadata, with
  no assumptions about guest layout.

### Actual C ABI layout and callback fixture

The [small owned ABI recipe](../recipes/abi/igata.toml) uses an explicit C
aggregate shim to query size, alignment and field offset, with actual
generated Rust tests of bounded string and buffer access, nullable
construction and RAII destruction. It also exercises a real C indirect call
through both a guest function table slot and an explicitly installed host
callback. Incorrect signature, uninitialized and out-of-bounds slots
are rejected. The generated Rust wrappers now distinguish function-table slots
from data pointers for the supported C i32-returning, zero- or one-i32-argument
signatures. Their types are `GuestFnI32` and `GuestFnI32ToI32` (including supported
resolved typedefs). Migrate an explicit raw table slot with
`GuestFnI32ToI32::from_slot(slot)` or `GuestFnI32::from_slot(slot)`; use
`.slot()` to recover the numerical table index. The types do not have memory
helpers and do not validate table contents or instance identity by themselves.
Pointer-to-array remains a data `GuestPtr`. Unsupported qualifying declarators
and complex callback signatures remain metadata-only; no native pointer is inferred.
Callback wrapper changes are an intentional API change, so review `api-diff`
and regenerate `igata.lock` explicitly.
The [actual typed-slot migration receipt](recipe-evidence/binding-abi-typed-local.json)
records corrected compiler build, 13 AST tests, actual generated guest/host
fixture tests (two passed), three specific compile failures (data vs slot,
memory helper on slot, signature mismatch), stale-lock rejection, reviewed
regeneration/locked rebuild, and package validation. Existing locked
`add` and `handles` recipes yielded byte-identical whole generated crates and
API snapshots. These results do not establish all C declarators or callbacks.
The first [actual Hosted recipe/CAPI receipt](recipe-evidence/binding-abi-first-hosted.json)
records source-build, locked generated test (two passed), offline package
and separate C11/C++17 standalone archive link/run (one passed). The historical raw-slot
lock generated by that job was committed; the [fresh committed-lock reproduction](recipe-evidence/binding-abi-locked-hosted.json) passed again with identical full crate package and exact lock, plus independent C/C++ test. This is not automatic by-value aggregate or general native
C++ ABI support.

## Updates and release checks

1. `fetch` obtains the pinned commit and checks any listed file digests.
   Cached Git checkouts must be clean, including untracked and ignored
   files. Keep generated files under `IGATA_WORK` so the next build sees
   the same source tree. This check also applies to `generate`.
   `update-check` compares upstream HEAD to the pin without changing files.
2. `build` produces a guest, bindings, the Cargo project in `crate/`,
   a minimal CycloneDX inventory and `igata.lock`. Review and commit the
   lock. Format 2 covers the recipe, tool identifier, guest and API digests,
   Git revision, declared source files, headers, notices and Rust tests.
   For additional inputs, set `source.sha256` explicitly. It does not attest the build or enumerate transitive native
   libraries. Pin the build image and SDK separately.
3. `generate` verifies the cached guest against the lock and regenerates
   Rust. `build --locked` rebuilds the guest and rejects drift.
4. `bindgen` refreshes the API snapshot in the work directory. Copy a reviewed
   baseline to `api.json` beside the recipe. `api-diff` exits nonzero on any
   changed, added or removed declaration.
5. `test` runs configured upstream tests and Cargo tests. `recipe-bench`
   runs configured benchmarks and Cargo bench. `package` runs configured
   upstream tests and offline Cargo packaging. Run `test` before packaging.
   The Cargo package allowlist tracks generated source files, including
   unchanged files. Obsolete sources left on disk by earlier builds are
   excluded. The generated crate includes Igata's MIT notice in
   `LICENSE-IGATA` alongside any `NOTICE-*` files from the source recipe.
   No command publishes a crate.

### Actual reviewed update and drift detection

The [local reviewed update receipt](recipe-evidence/reviewed-api-update.json)
records a small independent copy of `recipes/add`: the existing lock and API
were accepted, then a deliberate C declaration removal (`status`), type
change (`scale`), and addition (`increment`) produced exactly the three
expected qualified API markers and an exit-1 drift result. The stale lock
was rejected before building and remained identical to the old lock. After
review of the owned fixture, an explicit unlocked build and reviewed new API
baseline were followed by successful locked regeneration (all 16 generated
files identical), actual Rust integration tests (three calls, including
`increment(41) == 42`), and offline package verification. The archived API,
lock and test were checked against the reviewed inputs. A fresh independent
driver replay produced exactly the same complete crate hash. The real
project recipe was not changed.

Run the same isolated experiment with the pinned SDK and ordinary compiler:

```sh
python3 scripts/recipe-api-update.py --igata-bin target/debug/igata --output fresh-api-update
```

The [actual public drift receipt](recipe-evidence/upstream-drift-actual.json)
also records four existing Git-backed recipes: all four reported a
different remote HEAD than their pins, both through the actual read-only
GitHub monitor and through `igata update-check` (exit 1 specifically for
drift, not network failure). Their pinned revisions are not changed;
repository HEAD drift does not imply an available release or security fix.
An actual reviewed update/release of those external projects and full
toolchain attestations remain open. No crate was published.

When `split_crates` exceeds one, `package` regenerates a standalone crate
in `target/igata/<package>/package/` from the same Wasm and lock data.
It preserves the split workspace in `crate/` for subsequent tests. Cargo
verifies the package with a single crate, which may require more compiler
memory than a split build.

## SQLite owner example

The [memory-only SQLite recipe](../recipes/sqlite-memory/igata.toml)
builds the upstream amalgamation with a small, explicit C ABI. Its virtual
filesystem refuses file opens and path resolution. The clock and random
callbacks are deterministic test fixtures. This example is unsuitable for
production workloads that need time, entropy or persistence.

```sh
igata test recipes/sqlite-memory/igata.toml
```

The binding generator maps the constructor and destructor to a resource
guard. A reviewed [Rust API](../recipes/sqlite-memory/api.rs) copies SQL into
the guest's bounded input buffer. It rejects embedded NULs and inputs of
4,096 bytes or more before entering SQLite. The integer accessor reads the
first column of the first row and reports a type error for non-integers.
The hand-written `query` method calls the generated `call_db_rows` binding
and returns owned rows of integers, reals, UTF-8 strings, blobs and nulls.
It accepts a single read-only query. The guest rejects writes and PRAGMAs
during preparation. Additional statements are rejected before execution.
An empty result gives an empty vector. Invalid UTF-8 in a text value
produces a signature error.

After preparation the guest reuses the input buffer for the entire result.
The eight-byte header holds the total byte length and column count as
little-endian u32 values. Each cell has a one-byte SQLite type tag.
Integers and reals use eight bytes, text and blobs have a four-byte byte
count followed by the payload, and nulls need only the tag. Numeric fields
are little-endian. Results over 4,096 bytes fail with `SQLITE_TOOBIG`.
Opening another connection after drop starts with an empty database.

```rust
use igata_sqlite_memory::{api::{Database, Value}, Instance, Limits, wasi::Wasi};

let mut vm = Instance::new(Wasi::default(), Limits::default()).unwrap();
vm.export__initialize().unwrap();
let mut db = Database::open(&mut vm).unwrap();
db.execute("CREATE TABLE n(x INTEGER); INSERT INTO n VALUES (10), (32);").unwrap();
assert_eq!(db.query_i64("SELECT SUM(x) FROM n").unwrap(), 42);
let rows = db.query("SELECT x FROM n ORDER BY x").unwrap();
assert_eq!(rows, vec![vec![Value::Integer(10)], vec![Value::Integer(32)]]);
```
