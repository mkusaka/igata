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

## Memory bindings

An environment can list memory bindings alongside functions and globals.
For example, `(env $e (memory $src 1) (memory $large))` maps candidate
memory indices 0, 1 and 2 to the named source, module memory 1 and the
named large memory. The order inside the environment determines the
indices. Even a load with no explicit memory index requires a binding
for memory zero. The code memory supplied to `func.new` is used for
selection and grants no implicit permission to load or store through it.

The translator preserves each scalar, SIMD or atomic access's target, displacement
and alignment, including 64-bit displacements for memory64. It remaps
both operands of `memory.copy` independently. Address types, alignment
limits and offset widths are checked before a candidate becomes eligible.
The usual runtime bounds checks and growth limits apply when executing it.

## Validation and limits

- Bindings may use names or indices. The translator checks bindings
  even if no candidate references them. Numeric function bindings may
  not point at the generated site helpers. Missing bindings fail the
  module. A candidate referring outside the declared environment is
  ineligible at that site.
- Candidate bodies support up to 256 additional scalar or vector locals,
  constants, all i32 and i64 integer arithmetic and comparisons, shifts,
  rotates, bit counts and sign extension. The f32 and f64 operations
  include comparisons, arithmetic, rounding, trapping and saturating
  conversions, promotion, demotion and bit reinterpretation. Constants
  retain negative zero, subnormal values and NaN sign and payload bits.
- SIMD and relaxed SIMD use the same lowering as static guest functions.
  Lane immediates, constants and shuffle masks survive remapping. Atomic
  operations use the ordinary threads implementation, including fences,
  read-modify-write operations and wait/notify on shared data memory.
  Only the private code memory supplies the candidate bytes.
- Control includes empty and single scalar or vector result blocks, loops,
  conditionals, branches, branch tables, select, return and direct tail
  calls. Direct calls, global accesses, scalar memory loads and stores,
  memory size, growth, copy and fill use the declared environment.
  The translator validates each body under the site's requested signature.
- Each body is limited to 4,096 bytes. The module may have at most
  64 sites and at most 64 site/body pairs. Code memory must be private.
  Explicit acquire/release ordering, data-segment instructions, indirect calls and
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
cargo +ohm test --locked -j1 --test binary_draft environment
```

The [driver](../tests/fixtures/environment.in) checks mutation of every
byte of a ten-byte body, saved references, mutable global state, malformed
bodies, invalid types, integer traps, signed extrema, and fuel exhaustion
in a candidate loop. The [numeric fixture](../tests/guests/environment_numeric.wat)
and [driver](../tests/fixtures/environment_numeric.in) cover floating-point
signatures and bit patterns, conversion traps, memory remapping, growth
limits, invalid bindings, 64-bit displacements and out-of-bounds writes.
Each of these two fixtures exercises 21 bodies across three sites.
The [SIMD and threads fixture](../tests/guests/environment_simd.wat)
adds 18 candidates at a separate site. Its [driver](../tests/fixtures/environment_simd.in)
checks vector lane access, a shuffle, relaxed swizzle and invalid lanes.
Four agents perform 1,024 atomic increments. The test verifies every
returned old value and the final word, then checks timeout, wait and
notification on the same bound memory. The binary draft tests separately
exercise numeric indices.

Unit tests re-encode the generated WAT and compare bytes for 66 integer
operations, 70 floating-point operations, 27 scalar and bulk memory
operations, 236 SIMD operations, 20 relaxed SIMD operations and 67
threads operations. The translator uses the wasmparser visitor table
to identify supported instructions and immediates. The tests check that
the derived text mnemonics encode the original instructions.
Floating-point constants cover every exponent, both signs and four
significands per exponent, for 18,432 bit patterns across both widths.
