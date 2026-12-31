# Position-independent Wasm libraries

Enable the `components` feature to load a closed set of modules following
the [WebAssembly dynamic linking convention](https://github.com/WebAssembly/tool-conventions/blob/dddb5044c101ea82789825e8e6eb5e3c733eaade/DynamicLinking.md).
Each input is a core binary with a leading `dylink.0` custom section.
The CLI also accepts WAT containing the `@dylink.0` annotation.

```sh
igata link-dylink app=app.wasm --library math.so=math.wasm -o linked.wasm
igata compile linked.wasm -o generated
```

The Rust API accepts binary inputs. The result includes the load map and
the first address of the initial heap. A new instance of the resulting
core module runs its own initialization sequence.

```rust
use igata::dylink::{self, Layout};

fn load(app: &[u8], math: &[u8]) -> Result<Vec<u8>, String> {
    let image = dylink::link(
        "app",
        &[("app", app), ("math.so", math)],
        Layout::default(),
    )?;
    Ok(image.wasm)
}
```

## Resolution

- Supply the dependencies by logical name. The loader follows `needed`
  transitively, instantiates each library once and ignores unused inputs.
  Runtime paths expand `$ORIGIN` and `${ORIGIN}` from the logical name of the
  importer. The loader never opens files named in guest metadata.
- Strong definitions take priority over weak ones. The root has priority
  within a class, then the remaining libraries in initialization order.
  Hidden and local symbols stay private. Missing weak addresses resolve
  to zero. Calling an unresolved weak function traps.
- Ordinary backward calls link directly. Forward calls, including cycles,
  use typed indirect calls. One slot serves all aliases of each target
  function. This preserves address identity without rewriting the Wasm
  code section or embedding a runtime compiler.
- The generated environment owns the linear memory, indirect function
  table and mutable stack pointer. Imports constrain the resource types
  and limits. The layout reserves the stack, each library's aligned zeroed
  memory and null table areas, function pointer slots and optional spare
  capacity. Table index zero stays null for conforming inputs.
- The loader computes `GOT.mem` entries from exported offsets and assigned
  memory bases. Absolute symbols omit rebasing. `GOT.func` entries contain
  the corresponding table indices. The initialization function populates
  addresses, runs every `__wasm_apply_data_relocs`, then the original
  start functions, then every `__wasm_call_ctors`. Dependencies come
  first in each pass.

## Thread-local storage

Libraries with nonempty TLS export immutable integer constants `__tls_size`
and optionally `__tls_align` in bytes, along with `__wasm_init_tls` taking a
pointer. The loader lays out one aligned region per library and resolves
`GOT.mem` imports of symbols marked TLS against the relevant region.
Initial TLS setup follows the start functions and precedes constructors.
The load map reports the initial TLS base, byte count, alignment and each
library's offset.

With shared memory, the linked module includes a versioned
`igata.dylink.agent` section. For these images, generated `spawn_export`
and WASI `thread-spawn` run `__igata_prepare_agent` once before entering
each child. The initializer grows shared memory to reserve a private
stack and TLS block, sets the child's stack pointer, fixes up thread-local
addresses and calls the TLS initializers. Growth failure traps before
guest entry. The pages remain allocated for the lifetime of the memory.
An embedder using raw `fork()` to start a distinct agent must call this
initializer itself. A plain snapshot fork retains the current addresses.

## Limits and verification

`--stack-bytes` defaults to 65536, rounded up to a multiple of 16.
`--heap-bytes` and `--spare-table-entries` default to zero. In Rust,
set `Layout::stack_bytes`, `heap_bytes` and `spare_table_entries`.
Arithmetic overflow and incompatible limits fail during linking. Runtime
allocation remains subject to the guest instance's resource limits.

The loader targets position-independent applications and libraries with
C-compatible function signatures. They must share the imported memory
(64 KiB pages) and nullable function table when using these resources.
The loader does not open further binaries after compilation. Relocatable
object files and independently defined memories or tables require a
different loader. Missing strong symbols,
incompatible signatures and invalid initialization functions are errors.

The [integration suite](../tests/dylink.rs) runs generated Rust binaries
and checks symbol visibility, cyclic calls, alignment, repeated dependency
names, missing weak symbols, relocation and constructor order, active
elements, resource limits and a wasm64 CLI round trip.

## LLVM interoperability

With Clang and wasm-ld available, run the additional compiler test.

```sh
cargo test --locked --features components --test dylink clang_position -- --ignored
```

It builds a dependency and a consumer with position-independent C code for
both wasm32 and wasm64. An initialized function pointer and an initialized
data pointer exercise the generated relocation functions. The test checks
a direct call and a write through the imported data symbol. Ubuntu Clang
and LLD 18.1.3 use an i32 function table alongside wasm64 pointers. The
loader supplies both the wide `__table_base` and its `__table_base32` view
for this ABI. The table64 tests separately cover a fully wide table.
