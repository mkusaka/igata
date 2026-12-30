# Linking module and component imports

A module or component definition is resolved before generation. Build with the `components` feature or the `wit` feature. The following example supplies two definitions and keeps a function import for the host.

```sh
cargo +ohm build --locked --features components
target/debug/igata link-component tests/fixtures/link-consumer.wat \
  --import counter=tests/fixtures/link-counter.wat \
  --import worker=tests/fixtures/link-worker.wat \
  -o target/bound.wasm
target/debug/igata component target/bound.wasm next
target/debug/igata component target/bound.wasm 'job#step'
```

The two exports return 71 and 73. The input and providers can each be text or binary. Import names are matched exactly. Providers are independent definitions and must validate without access to the consumer's lexical scope. A provider's own declared imports are still supplied by its instantiation site. The command does not search the filesystem for dependencies.

The Rust API `igata::component::bind_imports(input, &providers)` takes a byte slice and a `BTreeMap<String, Vec<u8>>` and produces a validated component binary. Pass the result to another binding operation to add providers incrementally. Supply all required static definitions before compilation. Function, value, resource and instance imports retain their normal host interfaces.

## Validation and representation

Each provider replaces its import at the same position in the relevant index space. The linker checks the original consumer, the standalone providers and the combined component. Temporary ascribed exports check each original import contract even when the consumer never instantiates the provider. They are appended after user items and removed before the output is written. The [integration test](../tests/component.rs) compares single-pass CLI output with two successive library bindings and rejects a wrong kind, an unknown name and a structurally incompatible unused module.

A nested definition retains its declaring scope when passed through an exported instance or an alias. Repeated instantiation runs independent initializers and creates independent mutable state. The generated `component::MODULE_EXPORTS` and `component::COMPONENT_EXPORTS` lists retain root names and nested paths such as `bundle#worker`. Definitions are static. Function calls use the exports of their instantiated objects. The [static export guest](../tests/guests/static-exports.wat) exercises direct definitions, instance members, an outer alias and four independent counters.
