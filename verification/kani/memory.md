# Bounded verification of actual emitted memory roundtrip

`memory.py` extracts the actual fused i32 memory dispatcher, native address
calculation, checked window, deterministic metering tail and whichever
native word methods the compiler emitted. The original generic method
bodies (including their chunk and byte conversion calls) are copied
verbatim. If a newer compiler emits specialized u32 methods, those exact
bodies are copied instead. The harness keeps an eight-byte memory, symbolic
typed u32 address/value, u64 fuel, arbitrary low/high scratch and two
unrelated globals. It checks exact success, out-of-bounds trap, failure
before the first tick, partial store before the final fuel trap, and
unrelated-state preservation. All four reachability covers must be
satisfied. The bound is 64 and all normal Kani safety/unwinding checks
remain enabled. Intentional wrong stores and wrong fuel must each fail
only the named outcome assertion.

The initial preparation below used both the previously verified ordinary
compiler and a local specialized-runtime candidate. For each, one ordinary
wiring test with 160 finite address/value/fuel cases passed and the two
mutations were each rejected with exit 101. These finite wiring tests are
**not** Kani verification. The first Hosted memory attempt (run 52983395049, job 164047823846)
failed compilation because the standalone verifier's older prelude did
not bring `TryFrom` into scope (E0599). The proof harness now imports
the existing standard trait explicitly, preserving all extracted
executable bodies, and checks wiring under both Rust editions 2015 and
2024. Actual Hosted bounded proof remains required; the compilation
failure is not a proof.
The native cancel/deadline polling prefix, arbitrary-size memory,
module/link/execute refinement and the complete compiler remain outside
the model. No ordinary Cargo dependency or runtime overhead is introduced.

```sh
python3 verification/kani/memory.py --igata-bin target/debug/igata --output /tmp/igata-kani-memory --run-kani
```
