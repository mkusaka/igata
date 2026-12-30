# Function environments and finite code selection

The [JIT interface experiment](proposals.md) resolves a finite set of
`func.new` bodies at translation time. It can run on a host that permits
only ahead-of-time compilation. It cannot accept arbitrary new code at
runtime.

## Selecting code

The [fixture](../tests/guests/environment.wat) declares a function and
a global in the environment. Candidate bytes use the environment's
indices, starting at zero in each index space. The translator remaps
these to ordinary guest calls and global accesses.

```wat
(module
  (type $ty (func (param i32) (result i32)))
  (memory $m 1)
  (func $double (type $ty) local.get 0 i32.const 2 i32.mul)
  (global $counter (mut i32) (i32.const 7))
  (env $e (func $double) (global $counter))
  (data $code_call (i32.const 8) "\00\20\00\10\00\0b")
  (func (export "run") (param i32) (result i32)
    local.get 0 i32.const 8 i32.const 6 func.new $m $ty $e call_ref $ty)
)
```

Each named `$code_` data segment supplies a complete function body,
starting with the local declaration vector and ending with the final
`end`. There is no body-size prefix. The example loads parameter zero
and calls function zero in the environment. Invoking `run` with 21
returns 42.

The runtime compares the requested length and memory contents against
eligible bodies for that site. It compares eight bytes per unaligned
little-endian load, then any remaining bytes individually. All reads
use checked Wasm displacements. An out-of-bounds read traps. If no
candidate matches, the operation traps with `Unreachable`. A saved
reference continues to call the selected function after memory changes.
Re-selecting the same candidate at the same site returns the same
precompiled function identity.

## Validation and limits

- Bindings may use names or indices. The translator checks bindings
  even if no candidate references them. Numeric function bindings may
  not point at the generated site helpers. Missing bindings fail the
  module. A candidate referring outside the declared environment is
  ineligible at that site.
- Candidate bodies support up to 256 additional integer locals,
  constants, all i32 and i64 integer arithmetic and comparisons,
  shifts, rotates, bit counts, sign extension, wrap and extension
  between integer widths. Control includes empty and single integer
  result blocks, loops, conditionals, branches, branch tables, select,
  return and direct tail calls. Direct calls and global accesses use
  the declared environment. The translator validates each body under
  the site's requested signature.
- Each body is limited to 4,096 bytes. The module may have at most
  64 sites and at most 64 site/body pairs. Code memory must be private.
  Direct memory instructions inside a candidate, indirect calls and
  dynamically supplied environments are outside this subset.
- Generated selection and body code use the ordinary guest fuel, stack,
  depth and trap checks. Changing the comparison strategy can change
  the selection cost. A runtime decoder would also need to preserve
  distinct live identities, snapshot code bytes and account for
  environment calls across suspended guest frames.

## Verification

```sh
cargo +ohm test --locked -j1 --lib function_env
cargo +ohm test --locked -j1 --test proposals function_environments
cargo +ohm test --locked -j1 --test binary_draft finite_code_environment
```

The [driver](../tests/fixtures/environment.in) checks mutation of every
byte of a ten-byte body, saved references, mutable global state, malformed
bodies, invalid types, integer traps, signed extrema, and fuel exhaustion
in a candidate loop. The text fixture exercises 21 bodies across three
sites. The binary draft test separately exercises a numeric type and
memory index. The unit tests check all 66 supported non-constant integer
opcode spellings by encoding the generated WAT and comparing the bytes.
