# Reference-typed strings

Igata provides an opt-in Rust host for the
[JavaScript string builtins and Encoding API extensions](https://github.com/WebAssembly/js-string-builtins/blob/main/proposals/js-string-builtins/Overview.md).
The Wasm guest uses `externref`, immutable imported string globals and typed
GC arrays. These imports work without a JavaScript engine. The separate
experimental `stringref` instruction encoding is outside this adapter.

## Use a string host

A guest can import builtins and constants directly.

```wat
(module
  (import "strings" "!" (global $bang (ref extern)))
  (import "wasm:js-string" "concat"
    (func $concat (param externref externref) (result (ref extern))))
  (func (export "greet") (param externref) (result externref)
    local.get 0
    global.get $bang
    call $concat))
```

Compile this module with `igata compile`. In the generated crate use the
following Rust code to pass a host string through the guest.

```rust
use igata_guest::{Instance, Limits, Trap, strings::StringHost};

fn main() -> Result<(), Trap> {
    let mut host = StringHost::default();
    let input = host.insert("Hello")?;
    let mut vm = Instance::new(host, Limits::default())?;
    let output = vm.invoke("greet", &[input])?[0];
    assert_eq!(String::from_utf16_lossy(vm.host.get(output)?), "Hello!");
    Ok(())
}
```

The adapter is emitted only for guests that import the builtins or
immutable extern references in the `strings` namespace. The import name
becomes the string constant. The regular host keeps its own global lookup.
Use `StringHost::new(inner, max_units)` to wrap another core host such as
WASI. Non-builtin core calls and globals go to `inner`. A host that wraps
this adapter must forward `validate_import`, `string_constant` and
`call_gc` along with regular calls. The WASI thread host does this.

## Behavior

- `wasm:js-string` supports `cast`, `test`, `fromCharCode`, `fromCodePoint`,
  `charCodeAt`, `codePointAt`, `fromCharCodeArray`, `intoCharCodeArray`,
  `length`, `concat`, `substring`, `equals` and `compare`. Positions and
  lengths count UTF-16 code units. `insert_utf16` and `get` preserve
  unpaired surrogates. Equality accepts null. Ordering compares unsigned
  code units. The null handle is `u64::MAX`.
- `wasm:text-encoder` supports `measureStringAsUTF8`,
  `encodeStringIntoUTF8Array` and `encodeStringToUTF8Array`. UTF-8 uses
  replacement characters for unpaired surrogates.
- `wasm:text-decoder.decodeStringFromUTF8Array` strips a leading UTF-8 BOM
  and replaces invalid sequences with U+FFFD.
- Use a final, unshared `(array (mut i16))` for code units or
  `(array (mut i8))` for UTF-8 bytes, each in its own recursion group.
  The adapter checks the import signature before the guest starts and
  checks the array handle and full range before writing. A failed copy
  cannot leave a partial prefix. New arrays count toward the GC heap limit.

The default arena allows 1,048,576 units. Each distinct string costs its
length plus one. Repeated strings reuse the same handle. The host retains
interned strings for its lifetime. Clones share immutable content and
allocate new handles independently. Keep handles within the instance that
created them. Integrations using their own extern references must reserve
the two high bits set together for the string arena.

Run `cargo +ohm test --locked -j1 --test strings` for a generated multi-crate
guest exercising all 17 imports, malformed UTF-8, lone surrogates, null
handling, invalid code points, copy boundaries and signature errors.
