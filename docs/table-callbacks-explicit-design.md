# Proposed explicit full-signature callback extension

**Production extension not adopted.** An [isolated experimental candidate and measured projected runtime harness](verification-evidence/wide-callback-experiment/README.md) exists; full generated dispatch and compatibility acceptance are not yet verified. The existing public
`TableCallbackType::{I32, I32ToI32}`, `install_table_callback` and
`GuestFnI32`/ `GuestFnI32ToI32` remain the compatibility baseline.
Do not infer new signatures from table slot offsets, host function
addresses, or arity. The implementation/adoption and actual acceptance
runs require a separate scope decision.

## Existing boundary and the missing identity

The current generated support uses
`TABLE_CALLBACK_TYPES[rt.table_callback(id)?.kind.params().len()]`
and installation selects the same array by parameter count. This is
valid only for the two admitted signatures, which have different
arities and a fixed i32 result. A new i64-to-i64 callback has the same
arity as i32-to-i32; extending the array by count would not establish
the expected signature and could route the wrong type. The current
`table_callback_signature(params)` also hardcodes an i32 result;
the forwarding fallback in `src/invoke.rs` is explicitly i32-only.

## First independent runtime cut: explicit i64 to i64, no forwarding

- Keep the public legacy enum exactly two variants. A downstream
  exhaustive match on both variants must still compile without a
  wildcard. Keep the original install and legacy callback lookup
  signatures; no change to the legacy GuestFn bindings.
- Introduce an additive opaque `TableCallbackSignature` value with
  private representation and an explicit constructor/constant for
  `I64_TO_I64` only. Its full parameter and result arrays are
  `["i64"], ["i64"]`. An additive named host install method takes
  that value, not a raw numeric code or an inferred arity. Existing
  methods adapt internally to the explicit legacy identities.
- Internally use one private generalized registration record carrying
  the full signature identity and optional legacy kind. Keep the
  existing legacy `table_callback(id)` return shape by projecting
  records created through the legacy API; new internal
  `table_callback_full(id)` serves generated dispatch. Existing
  documented legacy API output and behavior remain unchanged. Do not
  supply a fictitious legacy kind for a wide callback.
- All new and legacy records use the same allocation identity and
  combined `max_table` definition quota; no separate ID namespaces,
  per-kind quota loopholes, reused callback IDs, or cross-instance
  ownership assumption. Snapshot, clone/fork, restore and resource
  checks retain the complete private records and reject oversize
  restoration before modifying destination state.
- Signature discovery uses the full parameter/result types and a
  unique canonical type, retaining existing exclusions for shared
  types, tables, continuations, and object types; restrict the new
  first admission to private table zero, table32 nullable func refs.
  Start with a locally declared private table; imported private table
  behavior of the existing API remains unchanged and extension to
  new installations in imported tables needs its own actual identity
  and loader evidence.
- Generate a **full-signature** mapping by explicit signature ID, not
  params.len(). The old generated public-hidden two-slot constant may
  remain an exact legacy compatibility projection. The extended
  dispatch target uses exact parameter/result shape and calls
  `Host::validate_import(module, name, params, results)` before
  registration. Host validation failure does not consume a slot or
  callback-definition quota. Invocation uses the existing checked
  indirect target type, ordinary native host raw u64 ABI (not a Rust
  function pointer) and unchanged fuel/cancellation checkpoints.
- Do not extend `--forward-invoke invoke_j` or legalized i64 wrappers
  in this cut. The legacy i32 fallback must be retained exactly.
  Full i64 legalization/forwarding is a distinct reviewed ABI task.

## Required actual runtime positive/negative evidence

Use the exact same generated Rust artifact with ordinary Cargo, and
retain the Wasm/type mapping, source, all generated source/manifest/
lock hashes and actual dependency graph. The fixture has declared
locally-owned table32 func refs and distinct types `() -> i32`,
`(i32) -> i32`, `(i64) -> i64`; check both legacy and wide
installations in separate slots in the same instance.

- Explicit wide host returning a full u64 bit pattern (including high
  32 bits, signed minimum, all ones, zero), typed guest results match
  the independent input/result oracle. No truncation to low bits.
- Same-arity i32 vs i64 calls in both directions must reject with
  `IndirectCallTypeMismatch` before host effect. Unknown/mismatched
  declared imports reject registration; out-of-range/occupied/null
  cases have exact existing traps and no unexpected host call. A
  host result of wrong arity rejects as a typed ABI error (completed
  host effects are not magically rolled back).
- An independently checked metering schedule from actual emitted
  tick sites covers fuel boundaries before callback, successful
  callback, remaining fuel and host calls, cancellation after
  successful explicit callback and post-callback host error
  precedence. Polling cannot bound a blocking native host
  implementation; no OS scheduling claim.
- Old and wide entries persist in the correct fork; restore an older
  checkpoint, replace a slot with another type, and prove stale ID
  never selects the replacement. Repeated registrations respect one
  combined definition quota, and restoring an oversized record set
  refuses atomically with prior host/table/limit state unchanged.
- Disallowed missing/nonunique type, shared table, table64 and
  unsupported reference-table fixture must not make the new install
  capability available. Reuse the existing full table-callback
  fixture (direct/forwarded i32, imported table and resource tests)
  and the B02 actual C ABI fixture as compatibility regressions.
- A tiny separate downstream consumer with an exhaustive two-case
  match of legacy `TableCallbackType` must compile. Legacy public
  binding signatures, nullable behavior, GuestPtr and pointer-to-array
  handling, C/C++ ownership, native link and reviewed lock/package
  constraints must remain callable as before; byte identity may not
  automatically transfer after an embedded runtime-source change.
- Formal evidence: connect the actual generated full-signature
  lookup/dispatch to the independent validated indirect-call source
  semantics and exact source/slot/fuel proof boundary. Mutate the
  mapping to use arity only and require precise rejection; data/host
  registration identity, full native runtime/scheduler and constructor
  refinement remain explicit separate work.

## Second independent binding cut, only after first passes

A reviewed explicit binding opt-in for just the exact signature could
  generate an opaque `GuestFnI64ToI64(u32)` with named slot access,
  not `GuestPtr`. Parse Clang's known desugared Wasm-width
  declarations, accepting only an exact canonical 64-bit integer
  parameter and result under the pinned WASI ABI (e.g. the
  appropriate `long long` typedef), not generic host C `long`,
  variadic or unprototyped declarations, unsupported qualifiers,
  nested callback types, or function-pointer casts. Preserve the
  existing metadata-only/refusal path for other signatures and
  old recipes unless they explicitly opt in. Keep direct/reviewed
  nullable result, typed raw slot and storage/pointer semantics
  distinct. Add source-built C fixture with wide guest callback and
  explicit installed host callback, correct high-bit values, wrong
  signature and invalid-table negative calls, typed compile-fail
  GuestPtr/mismatched slot, real API diff, old-lock refusal,
  reviewed lock regeneration and locked package verification.
  No claim of a general native C ABI from one Wasm callback signature.
