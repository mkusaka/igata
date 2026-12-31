# Running a guest

Compile a fresh, standalone crate, build it with Cargo in offline mode and launch its native executable in a child process.

```sh
igata run tests/guests/io.wat --arg echo --env X=1 --stdin hello
igata run tests/guests/io.wat mount --mount test=tests/guests/counter.wat
igata run tests/guests/counter.wat count 0x2
igata bench tests/guests/counter.wat count 2 --iterations 10000
```

The default export is `_start`. Positional arguments after the export are unsigned decimal or hexadecimal bit patterns. Pass a floating-point value using its IEEE bits. Guest stdout and stderr are forwarded after invocation. Nonempty results appear as a list of unsigned bit patterns on stdout. Preview 1 `proc_exit(0)` stops execution successfully. Traps and nonzero exits fail the command.

| Flag | Behavior |
|---|---|
| `--arg TEXT` | Append one WASI argument. No implicit program name. |
| `--env KEY=VALUE` | Append an environment entry. No inherited environment. |
| `--stdin TEXT` | Supply finite UTF-8 input. Defaults to immediate EOF. |
| `--stdin-file FILE` | Read up to 16 MiB of binary input from one regular file. Mutually exclusive with `--stdin`. |
| `--output-limit N` | Combined stdout and stderr budget in bytes. Defaults to 1 MiB. |
| `--mount NAME=FILE` | Snapshot one explicitly supplied regular file under the virtual root. Maximum 16 MiB per snapshot. |
| `--mount-dir NAME=DIR` | Copy a trusted directory tree under a new virtual directory for a core WASI module. Includes empty directories and hidden files. |
| `--scratch N` | Permit file creation in memory. Budget includes mounted bytes. |
| `--pages N` | Maximum number of 64 KiB memory pages. |
| `--depth N` | Bound nested calls. |
| `--fuel N` | Set the guest execution budget. |
| `--timeout-ms N` | Set a cooperative deadline starting at instantiation. |
| `--hard-timeout-ms N` | Parent-process watchdog covering guest startup, host imports, output and execution. |
| `--profile-funcs FILE` | Write per-function counts to a new file after successful execution. |
| `--iterations N` | Benchmark only. Defaults to 1000 invocations. |

Use synthetic values for CLI tests. Command-line arguments can be visible to other processes. The trusted runner reads mount sources before instantiation. The guest cannot reopen those host paths.

Use `--mount-dir` only on a tree you control and keep it unchanged while
the runner copies it. The copy uses separate metadata and read operations.
It rejects symbolic links, special files and non-UTF-8 entry names.
All mounts share the virtual filesystem budget of 1024 entries and 16 MiB
of file data by default. Each file is limited to 16 MiB even with a larger
`--scratch` budget. Scratch changes stay in memory. Mounted file contents
are read-only and nothing is written back to the source tree.

### Choosing a deadline

`--timeout-ms` sets a cooperative deadline within the guest runtime. It returns a typed trap at a budget checkpoint. Use `--hard-timeout-ms` as a second line of defense against blocking guest I/O or missing checkpoints. The parent checks the native child about every two milliseconds and kills and reaps it on expiration. Scheduling delays can defer enforcement. Both limits exclude code generation and the offline Cargo build. A killed guest may lose buffered output. The watchdog supervises the direct guest process. The built-in WASI host has no process-spawning capability. The watchdog is specific to the CLI, so applications embedding a generated crate must provide their own outer process limit if needed.

## Benchmark interpretation

Bench builds in release mode. Generation and Cargo build wall time are reported in microseconds. Instantiation and total call time are reported separately in nanoseconds. Calls reuse one mutable instance and share limits. The average includes dynamic export lookup, result allocation and host imports. Process startup, input loading and final output forwarding are outside the timed loop. A successful `proc_exit` ends the loop early and the report counts the actual calls. Use a repeatable export for measurements. Compare repeated samples on the same machine.

## Embedded Preview 1 host

```rust
use igata_guest::{Instance, Limits, wasi::Wasi};

let host = Wasi::builder()
    .arg("echo")
    .env("X", "1")
    .stdin(b"hello".to_vec())
    .output_limit(1024)
    .build();
let mut instance = Instance::new(host, Limits::default())?;
```

The module namespace is `wasi_snapshot_preview1`. Implemented imports cover argument and environment vectors, stream capture and input, virtual file opening, closing, read/write and positional I/O, seek, tell, file sizes, basic metadata, descriptor flags and rights attenuation, directory creation, removal, enumeration, file rename and unlink, preopen discovery, yield, process exit, and opt-in clocks and entropy. Inject clock and random providers with `Wasi::clock` and `Wasi::random`. No actual clock or random source is exposed by default.

The virtual preopen is descriptor 3, named `/`. Configure it through `scratch` or `mount_readonly`. Files are indexed by relative UTF-8 keys. Reject absolute paths, backslashes, NULs, empty components and traversal. Read-only snapshots remain immutable even in a writable root. Seek beyond EOF is allowed, and a later write zero-fills the gap within the byte budget. File metadata is synthetic. Storage limits count logical content, not allocator overhead. Limits include 1024 files and directories in total, 1024 handles, 4096-byte keys, 1024 iovecs and 16 MiB per transfer.

Directory handles resolve names relative to their own root. New handles cannot request rights beyond the parent’s inheriting mask. Closing a parent does not invalidate existing children. Scratch renames preserve open file handles. Removing an open file or replacing an open destination returns EBUSY. Directory renames and links are unsupported.

Polling is nonblocking. `poll_oneoff` reports readiness for streams, files and expired timers. Future timers with no other ready events return EAGAIN. A clock callback is required for timer events. Unsupported Preview 1 calls return ENOSYS, including symlinks and timestamp changes. The six standard but unimplemented fd renumber, fd/path timestamp-setting, link, readlink and symlink calls now have their canonical flattened Preview 1 ABI validated before guest initialization (see the [official wasi-libc declarations](https://github.com/WebAssembly/wasi-libc/blob/main/libc-bottom-half/sources/__wasilibc_real.c)). Valid calls still return ENOSYS without memory writes or capability changes; no filesystem or process functionality was added. [Actual verified generated fixtures](wasi-unsupported-abi-evidence.json) exercised all six valid denied calls together and six individual wrong-result declarations that rejected before start, plus the previous socket denial regression (19 direct-host tests passed, one existing manual case ignored). Historical unknown imports and the default no-network policy are unchanged. The four standard Preview 1 socket imports (`sock_accept`, `sock_recv`, `sock_send`, `sock_shutdown`) use their typed WASI ABI even though their calls return ENOTCAPABLE. Invalid signatures are rejected before guest initialization; denied calls do not acquire sockets or modify guest memory. No network capability is granted. See the [actual default-denial and ABI test receipt](wasi-socket-evidence.json): all 18 selected direct-host tests and two real generated CLI tests passed; one unrelated manual timing case was ignored. The raw ABI shapes follow [WASI libc's generated Preview 1 declarations](https://github.com/WebAssembly/wasi-libc/blob/main/libc-bottom-half/sources/__wasilibc_real.c). Broader opt-in network capability and complete specification coverage remain open. Other module namespaces trap. Guest pointer faults return EFAULT. This subset does not offer full Preview 1 compatibility or a live directory mount. Filesystem and stream operations are synchronous. Deadline checks cannot interrupt blocking user-provided callbacks. Running an executable as a child provides separate process state but does not configure an OS sandbox. Treat generated code, custom imports and compiler inputs according to your deployment's trust model.

## Checkpoints

Generated instances support checkpoints at export boundaries for any host that implements `Clone`.

```rust
let baseline = instance.snapshot();
let mut worker = Instance::from_snapshot(&baseline);
let mut second = worker.fork();
worker.invoke("step", &[])?;
worker.restore(&baseline)?;
```

Snapshot and fork copy private guest memory, globals, tables and live segment descriptors. [Shared memories](threads.md) keep their identity across branches. Restoring a snapshot cannot undo shared writes. Immutable segment payloads stay shared. Built-in WASI clones share stdin and read-only file contents. Each branch owns its descriptors, cursors, quotas and file names. A write to shared scratch data or captured output detaches only that file or stream, copying the retained bytes before mutation. Budget for the first write to each shared buffer and for branches retaining older data. Transient execution frames and registers are discarded. Host callbacks and custom host objects retain their own clone semantics. A checkpoint cannot reverse external side effects.

Fresh branches receive the snapshot's remaining fuel and absolute deadline, sharing its cancellation token. Restore keeps the destination's current limits, including remaining fuel, deadline and cancellation. Oversized restores fail before the destination changes. Restore replaces host capabilities, output, descriptors, scratch files and input position. Only use trusted snapshots within one authority domain. Budget checkpoint storage and branch count separately from per-instance limits.


## End-to-end Rust guest

```sh
rustup target add wasm32-unknown-unknown
cargo test --test run -- --ignored
```

The uppercase fixture compiles a standalone Rust command, imports Preview 1 directly, reads multiple 256-byte buffers and checks the generated executable’s stdout byte for byte. The fixture’s guest-side foreign declarations require unsafe calls. The generated host still forbids unsafe code. The local Ohm run checked 910 bytes of mixed-case ASCII input, including a short final read and EOF.


## Robustness checks

`cargo test --test robustness` uses a fixed seed to vary arguments, descriptor numbers, guest memory lengths, memory contents and argument counts across the supported Preview 1 imports. Assertions cover immutable snapshots and output and storage quotas. The same target checks invalid section lengths, malformed code, truncated modules and incompatible versions against a pre-existing generated output. The watchdog integration test uses a spinning guest, a generous fuel budget and an independent longer cooperative deadline to distinguish parent termination from a guest trap.

## Validating host signatures

Generated instances call `Host::validate_import` before initialization, including the Wasm start function. The built-in Preview 1 host checks the parameter and result types of each implemented import, including 64-bit file offsets and timestamps. A mismatch produces `Trap::InvalidArguments` before any guest-triggered host effects. Unknown imports remain lazy and fail only when invoked. Custom hosts default to accepting signatures. A host delegating calls to `Wasi` should also delegate signature validation.

The regression suite checks mismatched declarations, denied imports, invalid clock and entropy destinations, cancellation during a synchronous callback, and memory and table faults that cross the end of a valid range. After a failed transfer, tests compare the entire affected memory and neighboring memory with their original contents.
