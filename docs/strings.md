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

## JavaScript primitive imports

The same adapter implements the 20 imports in the
[JS Primitive Builtins draft](https://github.com/WebAssembly/js-primitive-builtins/blob/5e5973510b4ef20d980102a1ecd358e9e8064372/proposals/js-primitive-builtins/Overview.md).
The draft uses ordinary core imports. A guest can use these imports without
a JavaScript engine, including when it has no string operations.

| Module | Functions |
|---|---|
| `wasm:js-string` | `fromI32`, `fromU32`, `fromI64`, `fromU64`, `fromF64` |
| `wasm:js-number` | `test`, `testI32`, `testU32`, `fromI32`, `fromU32`, `fromF64`, `toI32`, `toU32`, `toF64` |
| `wasm:js-boolean` | `test`, `cast` |
| `wasm:js-undefined` | `test` |
| `wasm:js-symbol` | `test`, `equals` |
| `wasm:js-bigint` | `test` |

All constructors return `(ref extern)`. The input to each type test is
`externref`. Tests return zero for null or other types. Integer tests and
extractions reject fractional values, negative zero, out-of-range values,
infinities and NaNs. Numeric string formatting emits `0` for either zero
and uses JavaScript's fixed-point interval from 1e-6 inclusive to 1e21
exclusive in absolute value. Exact decimal ties use the even coefficient.

Use `insert_number` and `number` to exchange binary64 numbers. Signed
31-bit integers share Wasm's immediate i31 representation. All other
numbers are interned by bit pattern, preserving negative zero and NaN
payloads. `boolean` and `undefined` return immediate handles. Supply them
as arguments or return them from the wrapped host's global lookup.
`symbol` creates a fresh identity. Reuse that handle for a registered
symbol. Symbol equality accepts null on either side and traps on other
types. The embedder owns arbitrary-precision integers. `insert_bigint`
associates a stable host key with a BigInt handle and `bigint_key` recovers
it. The proposal specifies only a type test for that value.

Each new boxed number, BigInt key or symbol costs one arena unit.
Immediate values and lookups of already interned values cost nothing.
All handles belong to the creating instance and its existing snapshots.

```sh
cargo +ohm test --locked --offline -j1 --test primitives --test strings
```

The [generated guest](../tests/guests/primitives.wat) exercises all 20
imports and an ordinary host global. The [Node oracle](../tests/fixtures/primitives.js)
uses JavaScript's own number formatting and integer tests for 43,020
binary64 inputs. The corpus includes 4,096 decimal ties, every normal
power of two with both adjacent bit patterns, special values, conversion
boundaries and 32,768 seeded random inputs. The runner also compares
round-trip bits, integer results, traps and symbol identity.
