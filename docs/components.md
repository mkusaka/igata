# Components, WIT and WASI 0.2

The `components` feature adds static component linking to the compiler. The
`wit` feature includes it and adds interface decoding and printing. Neither
feature adds a Wasm engine to generated projects.

## Run a component

From the repository root with Ohm, mold and a warmed dependency cache:

```sh
cargo +ohm build --locked --features wit
target/debug/igata wit tests/guests/component.wat
target/debug/igata component tests/guests/component.wat utf16 'λ and 🐈'
target/debug/igata compile tests/guests/component.wat -o target/example-component
cargo +ohm build --offline --manifest-path target/example-component/Cargo.toml
```

`igata wit INPUT` prints the reconstructed world and its referenced packages.
The reader accepts text or binary components and binary WIT packages. It
omits documentation comments. The generated guest does not need wit-component
or wasm-encoder.

`igata component INPUT` invokes a versioned `wasi:cli/run@0.2.x#run` command.
Give a second positional argument to select a root function or
`interface#function`. The remaining positional arguments are parsed as
scalars, strings or UTF-8 bytes according to the signature. For nested values
use the library. Guest arguments and environment variables must be supplied
explicitly with `--arg` and `--env KEY=VALUE`. Standard input can come from
`--stdin TEXT` or `--stdin-file FILE`. The runner passes through limits on
fuel, pages, call depth, captured output, deadlines and process runtime.
Profile collection is currently specific to the core runner.

## Embed the generated crate

```rust
use igata_guest::{component, ComponentValue as V, Instance, Limits, Trap};

fn example() -> Result<(), Trap> {
    let mut guest = Instance::new(component::Preview2::default(), Limits::default())?;
    let input = V::String("text".into());
    let result = guest.invoke_component("utf8", &[input.clone()])?;
    assert_eq!(result, Some(input));
    Ok(())
}
```

`component::exports()` lists the callable names. Implement `Host::canonical`
to supply your own imports. It receives interface and function names and
owned, checked argument values by slice. Return `Ok(None)` for a void function.
Core imports still use `Host::call`. Handlers are trusted capabilities and
must bound their own allocation, latency and effects. The [fixture](../tests/fixtures/component.in)
shows both a custom import and a WASI host.

| WIT type | ComponentValue representation |
|---|---|
| Signed or unsigned integers | Signed or Unsigned, range checked on lowering |
| Float, bool, character, text | F32, F64, Bool, Char, String |
| list of u8, other list | Bytes, List |
| Record or tuple | Product in declaration order |
| Variant, option, result, enum | Case with zero-based discriminator and optional payload |
| Flags | Unsigned bitmap, up to 32 flags |
| Resource | Handle scoped to the host instance |

## What is linked

1. Validate the complete component. Track core definitions, instances,
   aliases, imported functions, typed canonical lifts and lowers separately.
2. Resolve each core import to a specific earlier definition or lowered
   callback. A multi-module index remap preserves shared references to the
   same memory, table and function. This lets a Rust toolchain's indirect
   lowering shims and table fixups run alongside the application.
3. Revalidate the fused core through the ordinary Igata pipeline. Keep the
   guest implementations of allocation and post-return cleanup reachable.
4. Emit synchronous canonical adapters. They handle direct parameters, an
   indirect argument record above 16 flat values, indirect multi-slot results,
   nested memory layouts and UTF-8, UTF-16 and compact Latin-1/UTF-16 strings.
   Nested allocation saves caller state, shares the fuel budget, protects
   suspended GC references and prevents callbacks from the allocator.

The compiler bounds expanded type descriptions and rejects unsupported
instructions. Memory pointers, alignment and lengths are checked before
access. The lifting budget is 16 MiB per imported argument set or exported
result. This is a logical budget, independent of the runtime memory cap.
Adapters require private 32-bit memories. Executable nested components,
non-i32 resource representations, re-lowering guest lifts,
asynchronous canonical functions and component start sections remain
unsupported. Forwarding components that simply export imported functions
are supported. A core start function must belong to the final core instance.

## Resource lifetime

Each generated instance owns a lazy table of up to 65,536 live handles.
A guest handle tracks its resource type, representation and ownership.
Aliased types share identity. An aggregate transfer validates every handle
before consuming an owner. Duplicate moves, wrong types and stale guest
handles trap. A borrowed handle must be released before the export returns.
Handles from failed argument lowering are discarded. Leaked borrowed handles
are revoked on return or trap. For a borrow of a locally defined type the
guest receives the representation directly.

Local i32 resources support `resource.new`, `resource.rep` and `resource.drop`.
Dropping an owner removes the entry before invoking the optional guest
destructor, even when that call traps. Nested calls reuse the original
instance and fuel budget. The adapter limits nested allocator and destructor
calls to eight levels. For an imported type the host receives a
`resource-drop` callback with the type ordinal as the function name and
the representation as its argument. Embedders are trusted to provide
valid representations and respect the lifetime of transferred owners.

## Preview 2 capabilities

The optional `component::Preview2` host supplies explicit input buffers,
environment, CLI exit status, bounded stdout and stderr, stream resource
handles, ready-event polling, and optional clock and random providers.
No clock, random provider, files or mutable storage are granted by default.
Unsupported callbacks fail with a trap. Polling a future event cannot
block the process indefinitely. A request that would need to block returns
an unsupported-import trap.

`--mount NAME=FILE` snapshots one regular file up to 16 MiB as
`/guest/NAME`. `--scratch BYTES` allows a guest to create files up to an
aggregate byte limit in that virtual directory. Reads, writes, stat,
directory iteration, stream I/O, resize and unlink operate on private
buffers. Snapshots are immutable and files use copy-on-write across host
clones. A removed file remains accessible through already-open handles.
Names must be single path components. The directory holds at most 4,096
file slots and the host permits 65,536 live handles. Guest paths are never
passed to native filesystem operations. There is no networking, nested
filesystem, symbolic-link support, general asynchronous I/O or complete
Preview 2 conformance.

## Verification

```sh
cargo +ohm test --locked --features wit --test component -j1 -- --test-threads=1
bash scripts/wasip2.sh
```

The first suite tests extraction, WIT signatures, a CLI call and a generated
project with three Cargo code shards. It checks host calls and memory sharing,
Unicode encodings, lists, options, results, a 17-field indirect tuple,
post-return behavior, malformed UTF-8, invalid discriminators, bounds traps,
resource creation, type mismatch, stale handles, guest destructors, duplicate
ownership transfers, failed argument lowering, borrowed handle cleanup,
immutable mounts and quota enforcement.

The second uses a Rust compiler with the `wasm32-wasip2` target installed.
It builds [a Rust command](../tests/guests/preview2.rs) with its toolchain's
normal component linker. The test checks arguments, environment isolation,
standard streams, immutable mounts and private file creation, readback and
deletion. To use another prebuilt copy of that same command set
`IGATA_WASIP2_INPUT`. Set `IGATA_BIN` to an Igata compiler built with
component support. The CLI compiles the generated project offline.
