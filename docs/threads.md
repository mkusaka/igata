# Shared linear memory and guest threads

The translator validates the core threads proposal and emits checked memory operations. A guest with a shared declaration or import gains two ways to start an OS thread. For host-directed work pass a scalar export to `spawn_export`. For a guest using the WASI threads ABI explicitly enable `wasi.thread-spawn` on an initialized instance.

```rust
let vm = Instance::new(host, limits)?;
let a = vm.spawn_export("bump", &[4096])?;
let b = vm.spawn_export("bump", &[4096])?;
a.join().expect("first agent panicked")?;
b.join().expect("second agent panicked")?;
```

The host must implement `Clone + Send + 'static`. Each agent receives its own registers, guest stack, private tables, heap, private globals, private memories and cloned host. Host-defined clone semantics still apply to external resources. Shared memories retain identity across forks and snapshots. Restoring a checkpoint cannot undo shared writes. A fresh `Instance::new` creates a new group, even for imported memories. With the components feature, `igata::component::link_core` resolves memory imports across a closed, ordered set of modules before generation. The resulting instance owns the linked memory. Independent instances do not share it.

```rust
let mut vm = Instance::new(host, limits)?.into_threaded(8)?;
vm.invoke("_start", &[])?;
vm.host.join_all()?;
```

The second example assumes a returning command with a `wasi_thread_start(i32, i32)` export. Keep that export when using `--entry`. The child receives a positive thread ID and the guest's argument pointer. Negative spawn results indicate resource exhaustion. The cap counts total guest-created threads over the group's lifetime, including descendants. The private state template is captured at `into_threaded`, so start functions and active data writes do not run again. Call `join_all` from the owner after the last root call, including on errors. It joins descendants and reports a child failure. Hosts manage process exit, cancellation, deadlines and panic policy. A guest that needs to spawn from its module start function requires a custom embedder.

## Memory model and budgets

- Each shared memory has one mutex for the byte buffer. A separate read-write lock protects one temporary aligned atomic word. Ordinary loads and stores, vector operations, bulk operations, host callbacks, growth and wait registration synchronize through the byte-buffer lock. Before accessing the bytes, the lock owner drains active batches and writes the word back. No byte slice overlaps a live atomic operation.
- A countdown of invariant read-modify-write instructions can reuse the word for up to 64 iterations. Each iteration preserves its own sequentially consistent operation at the original width. Batches at the same address and width may proceed concurrently. Other widths and addresses synchronize before changing the word. Targets without 64-bit atomics repeat the scalar path. See the [measurements](optimization-audit.md#invariant-atomic-countdowns), [runtime tests](../tests/atomic_fetch.rs) and [compiled guest tests](../tests/atomic_loops.rs).
- `rt.memory` holds private bytes only. Use `rt.with_memory` or `rt.with_memory_mut` for a primary memory of either kind. `rt.shared_memory(index)` returns a clonable handle for a shared region. Use `with_bytes` to inspect that handle. Never block on another agent, re-enter the region or retain the slice during these callbacks. Host imports borrow the primary memory under the same rule.
- Growth is serialized across the group. A high-water reservation per memory ensures that concurrent growth cannot exceed the aggregate page limit. Private memory growth in one branch can conservatively reduce subsequent growth elsewhere.
- Waiters compare and register under the memory lock. Notification chooses up to the requested number at one address. A waiting agent releases the lock and checks deadlines and cancellation at most every five milliseconds plus scheduling and lock contention. A runtime interruption observed when the agent reacquires the memory lock takes precedence over a wake. A notification that already removed the waiter still counts it. The same limit check runs before returning an immediate mismatch or timeout, without spending fuel. Zero means woken, one means a mismatched value and two means timeout. An unaligned atomic or a wait on unshared memory traps.
- Fuel, stack and heap limits are per agent. The cancellation token is shared and the absolute deadline is inherited. Bound total OS resources separately. Shared managed objects have a separate lifetime and quota. POSIX process semantics are outside this runtime.

## Tests

`cargo test --test threads -- --test-threads=1` needs Node.js. The exact same Wasm module runs in V8 and generated Rust for 4,032 cases across all 63 load, store, exchange, compare-exchange and arithmetic subopcodes. Each case checks the returned value and all eight bytes around the operation. A separate split-crate guest covers eight-thread contention, selective wakeups, nested WASI spawn, spawn limits, cancellation, deadlines, out-of-bounds and alignment traps, vector writes, bulk copies, unshared state and concurrent growth across memory32 and memory64.

## Real pthread guest

Set `WASI_SDK_PATH` to the WASI SDK 35 installation root, then run
`bash scripts/pthreads.sh`. The script compiles [C code](../scripts/workloads/pthreads.c)
and the SDK's actual pthread implementation with `wasm32-wasip1-threads`,
`-pthread`, imported shared memory and a 32 MiB growth cap. The [Rust
driver](../scripts/workloads/pthreads.rs) executes the generated command with
a four-thread allowance. Each worker checks its initialized TLS through
its return value. The parent and workers rendezvous on a mutex and a
condition variable. The guest checks 8,192 atomic increments and a mutex-
protected sum of 110,592, joins all workers, and reports success through
WASI stdout. The host checks the exit status, the output and child traps.
A local Ohm and mold run passed 64 repeats of this generated test.

## Ordered memory operations

The AOT reader and the runtime `func.new` decoder accept explicit `seqcst`
and `acqrel` orderings after a memory index. Read-modify-write operations
encode the acquire and release halves in separate nibbles. Execution uses
the stronger sequential ordering in both cases. Offsets are unsigned 64-bit
LEBs, including padded encodings. For a memory32 or an array, validation
also constrains the decoded value to fit in 32 bits. The [ordering
matrix](../tests/atomic_ordering.rs) compares all 63 scalar opcodes on
memory32 and memory64 against an integer model, including short-width
compare-exchange, bad orderings and traps.

## Shared globals, tables and managed objects

Instances publish declared shared entities after initialization. Forks share
a mutex-protected store. Each access selects the shared slots and restores
the agent's private slots on return, including trap returns. The lock gives
acquire-release operations the stronger sequential ordering. The memory
fence uses sequential consistency and the pause hint lowers to
`std::hint::spin_loop`.

Shared object handles carry a namespace bit. Private collections cannot
move or recycle shared references. The bounded shared store retains objects
until the last agent releases the group. It does not run a concurrent
collector. Checkpoints preserve the identity of that group. Rollback of
private guest state leaves other agents' writes visible. The [shared
guest](../tests/guests/entities.wat) exercises global, table, struct and
array operations across agents and restored checkpoints.
