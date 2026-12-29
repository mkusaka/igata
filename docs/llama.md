# Stage 12 experiment with llama.cpp

Run `bash scripts/llama.sh` from the repository root with Cargo, Node.js, curl, tar and sha256sum available. For local Ohm builds use `RUSTUP_TOOLCHAIN=ohm bash scripts/llama.sh`. Set `IGATA_BIN` to use an existing translator. To replay with no npm access, set `IGATA_LLAMA_ARCHIVE` to a local copy of the [pinned archive](https://registry.npmjs.org/@wllama/wllama/-/wllama-2.3.7.tgz).

The script checks the SHA-256 digests of both the npm archive and its single-threaded WebAssembly member. It never installs the package, runs package scripts or fetches model weights. A temporary workspace holds the extracted module and generated project.

## What ran

The `@wllama/wllama` 2.3.7 module is 2,158,740 bytes with 1,881 functions, 21 imports and 2,048 initial pages. The harness raises the guest page limit to exactly 128 MiB for this module. V8 runs the original binary with throwing import stubs. Igata validates the module and emits Rust for the following selected exports and their reachable code. The names come from the package's single-threaded JavaScript glue and apply only to this pinned build.

| Export | Purpose | Check |
| --- | --- | --- |
| E | Emscripten aligned allocation | Five live 64-byte-aligned buffers from 1 to 4,096 bytes |
| J | Read stack pointer | Initial value 847,200 and nested positions |
| I | Allocate stack space | Five 16-byte-aligned frames |
| H | Restore stack pointer | Exact return to the initial value |

Both engines matched the recorded pointers. The generated guest also retained distinct heap byte patterns across stack writes. The local Ohm run passed with one Cargo job and debug information disabled. The script uses ordinary Cargo in CI.

## Inference

Run `RUSTUP_TOOLCHAIN=ohm bash scripts/inference.sh` for the full module.
The script verifies the archive, Wasm and stories260K GGUF digests.
Use `IGATA_MODEL` to supply the same file offline. Model bytes are exposed
through a read-only in-memory descriptor with seek and vectored reads.
The first version stopped at a zero-length vector, which broke GGUF magic
detection. A read now continues through empty entries.

The [test](../scripts/workloads/inference.rs) initializes the runtime,
loads the 512-token vocabulary, decodes from token 1 and feeds back the
highest-ranked token four times. It checks the context position, ordered
probabilities and V8 reference IDs 403, 407, 261 and 378. This covers
one small model and single-threaded greedy decoding.

The [generated Rust run](https://github.com/mkusaka/igata/actions/runs/52593709853/job/162741509067)
passed on InstaBox with upstream Cargo, including the four feedback steps.
