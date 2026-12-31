# Bounded actual signed-remainder verification

Pinned Verus does not support the actual native `wrapping_rem`
primitive used by signed i32/i64 remainder. This separate Kani candidate
extracts the exact selected native arms and the actual emitted
fixed-opcode dispatcher for each of the two Wasm fixtures. It uses the
shared native projection validator: omitted setup is only the audited
total primitive casts, and all omitted arm selectors are disjoint. The
entire helper, projected body, dispatcher and deterministic native tick
tail are independently identified by hashes. No runtime source is
modified, no tool dependency is added to ordinary Cargo, and native
host cancellation/deadline polling and linking/dispatch are not modeled.

The **bounded domain** is a symbolic i8 value or one of seven represented
integer boundary alternatives per operand, with arbitrary upper 32 slot
bits for i32. Fuel, initial scratch/high slots, two globals and four
memory bytes are arbitrary within the named model. This is not full
i32/i64 signed-range equivalence. The independent reference computes
signed mathematical values by bit-width decoding and takes remainder
as `a - q*b` using a widened i128 truncating quotient. Even MIN/-1 fits
the wider arithmetic, and remainder at this pair is **zero, not an
overflow trap**, unlike signed division.

The intended Kani check requires five reachability covers (insufficient
entry fuel, zero-divisor trap, MIN/-1 result, other successful remainder,
and insufficient exit fuel) and exact assertions for outcome, partial
scratch/fuel and unrelated state. Unwind bound 64 retains all safety and
unwinding checks. Each of four deliberately changed models (wrong value,
zero trap, false MIN/-1 overflow and wrong terminal fuel) must fail only
the named outcome assertion. The gate rejects absent/undetermined
properties and unsatisfied covers. A setup failure, timeout or aborted
runner does not count as proof.

Local preparation **only** passed ordinary finite wiring in Rust 1.101
in both the guest edition 2024 and standalone edition 2015: 972 i32
and 486 i64 cases each edition (2,916 total), and all 16 intentional
ordinary-mutant executions returned exit 101 with the intended label.
The exact generated and ordinary-log hashes are recorded in
`signed_rem_initial_preparation.json`. These are not Kani results.
Use the isolated pinned Kani 0.69.0 toolchain in separate jobs for these
two operators:

```sh
cargo build --locked --bin igata
python3 verification/kani/signed_rem.py --igata-bin target/debug/igata \
   --compiler-source-revision "$(git rev-parse HEAD)" \
   --op i32_rem_s --output /tmp/igata-rem32 --run-kani
python3 verification/kani/signed_rem.py --igata-bin target/debug/igata \
   --compiler-source-revision "$(git rev-parse HEAD)" \
   --op i64_rem_s --output /tmp/igata-rem64 --run-kani
```

The runner persists an exact started receipt before each verifier process,
then its raw output and SHA-256, strict accepted/rejected/timeout status
and compact receipt immediately. It continues later variants after
a normal timeout/rejection, and writes the aggregate progress file after
each case. A runner shutdown can strand a started receipt; it does not
mark that case verified. `--variant` can run a subset for diagnosis,
but a partial accepted subset cannot produce the all-cases evidence.
Five synthetic runner tests cover accepted results, raw timeout and
continuation, wrong assertion/missing cover, undetermined/digest mismatch
and partial-registry rejection. These tests are not model checks.

Kani remains unexecuted locally. The independent actual GitHub Hosted
[run 52992335212](https://github.com/mkusaka/igata/actions/runs/52992335212)
at revision `29e89fa6650ace7187aec8d6471127176ea1bcec33502178cfc7b420af0e4483`
completed both scoped jobs successfully. i32 job 164077798787
and i64 job 164077798319 each checked **292 properties with five
satisfied covers**, and all four deliberate negative models per
operator exited 1 with precisely the named outcome assertion failing,
also with all five covers satisfied. Both jobs logged the complete
`bounded_model_check_passed` aggregate with five accepted variants,
no timeouts/undetermined properties or unexpected failures.
Kani 0.69.0 / CBMC 6.11.0, generated source hashes, independent job
metadata and per-variant raw output hashes are recorded in
`verification/kani_signed_rem_hosted_evidence.json`. Uploaded artifacts
are IDs 18341420878 (i32) and 18341590694 (i64); raw artifacts remain
retained in Actions and were not materialized into the local workspace.

This is actual bounded model-check evidence for the domain above, not
a full-range signed remainder theorem, Verus support, or whole-runtime
refinement. No ordinary runtime implementation has been changed.
