# WebAssembly custom metadata

`igata inspect INPUT` reports module and function names, locals, labels,
types, tables, memories, globals, element and data segments, fields, tags,
function type parameters and tag parameters. Indirect names use an
`owner.index` pair. For example, `name label 3.1 "retry"` describes the
second label in function 3, in source order. Type parameter names use the
type index as owner. Tag parameter names use the tag index.

Inspection quotes names, escapes control characters and replaces debug
names containing a path separator with `<path>`. The compiler never copies
the name section to generated source. Import and export names remain
part of the guest ABI. Keep sensitive information out of those names.

## Compilation hints

Igata reads three custom sections from the
[compilation hints proposal](https://github.com/WebAssembly/compilation-hints).
Each begins with a vector of function indices and their hint vectors.
Offsets are relative to the first byte of the function's local declarations.
Inspection prints the supplied hint at `function+offset`. The compiler applies
only hints it can associate with the corresponding code.

- `metadata.code.compilation_priority` uses offset zero. Functions at the
  lowest optimization priority get the larger hot code budget. If no
  optimization estimate is present, the lowest compilation priority wins.
  The reserved optimization value 127 excludes one-time setup routines from
  promotion. AOT compilation still emits all reachable bodies.
- `metadata.code.instr_freq` uses the encoded log frequency. Values above
  32 promote a direct callee or the function containing a loop. Value 127
  requests aggressive optimization. Zero suppresses promotion from that
  site. A new hint replaces the current value. Control-flow boundaries
  restore the neutral value 32.
- `metadata.code.call_targets` pairs function indices with percentage
  shares at a `call_indirect` or `call_ref` instruction. A compatible
  defined target at a neutral or hotter site can receive the hot budget if
  it accounts for at least half an expected call per function entry.
  Duplicate targets or a total above 100 invalidate the hint.

The hot set controls leaf inlining budgets, cold placement and grouping
across generated crates. These preferences do not force an inline or stop
ordinary compiler optimizations. Explicit hot function profiles take
precedence. Instrumentation, size and fast-build modes skip these hints.
No supplied hint changes reachability, validation, fuel charges or dispatch
checks. Malformed optional data is ignored. The
[extended name section](https://github.com/WebAssembly/extended-name-section)
and hint tests use the binary formats, including custom sections appended
after the code. The text frontend also accepts raw WAT custom sections.

The following example assumes the optional local Ohm toolchain is already
available. The [README quickstart](../README.md#try-a-guest) describes the
ordinary CI's upstream Rust version and prerequisites. The example is
not a recorded local test result or a requirement to change your default
toolchain.

```sh
cargo +ohm test --locked -j1 --test metadata -- --test-threads=1
```
