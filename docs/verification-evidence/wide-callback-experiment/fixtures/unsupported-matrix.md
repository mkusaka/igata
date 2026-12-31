# Full compiler experimental acceptance (not yet executed)

- Positive exact declared table32 nullable funcref above, full and split3
  compilation, legacy exhaustive enum consumer, existing imported/forwarded
  fixture and B02 typed slot API/lock/package regressions.
- Independently validated table64, shared, imported table zero, nonnullable
  function table, externref table, no table, missing (i64)->i64, type
  (i64)->i32, (i32)->i64, and ambiguous full canonical type cases.
  Check the emitted full mapping's exact None for the new signature or
  absence of callback support where no legacy signature is admitted.
  An invalid Wasm fixture must be reported as validation failure rather than
  proof of callback refusal. Legacy admitted i32 mappings in imported tables
  must still work. Explicit --forward-invoke invoke_j is not extended.
- Distinct same-arity i32 vs i64 import/site mismatch, full i64 positive
  high bits/raw/typed results, exact ordinary graph and generated file hashes.
  Independent generated caller tick inspection and exact 0..6 fuel trace,
  bad host result arity, host cancellation/error precedence and call counts.
- Low-level wide registry cannot skip Host::validate_import. The raw
  runtime API is host-owned; no guarantee for an embedding deliberately
  mutating trusted runtime storage. New signature only type-admitted
  invocation, not ambient permission or shared/imported-table support.
- New metadata count/whole Wasm validation, complete native dispatch,
  compiler runtime/GC/state/refinement, and ordinary B02 actual C/C++ recipe
  package evidence are separate from the passed source-linked harness.
