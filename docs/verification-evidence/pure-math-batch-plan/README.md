# Bounded independent pure mathematical proof batch (prospective)

The five inert candidates are not adopted compiler changes or previously established proof coverage. They are individually checked in fresh, separate source directories against the immutable base commit `92f87565da4154d702a93f49c5d89b627aec5c33e6ad9b94478c7bf844780a31` and exact tree `711091708761e439e38751df75f29d56c89b68e69c53396ae03f7c4361f198f8`. The source and dependency digests and intended negative locations are in `cases.json`. The predicted counts are strict gates and not observations. Existing historical source proofs are inherited obligations, not new distinct claims.

| Candidate | Prospective positive count | Required exact deliberate postcondition failures |
|---|---:|---:|
| Resolved i31 | 434 (427 imported) | 10 |
| Generic finite first-failure fold | 5 | 5 |
| Arena epoch/lease model | 10 | 6 |
| Spool descriptor flatten/decode/order | 13 | 9 |
| Prepaid fill abstract batch model | at least 194 (185 imported); actual positive count must equal negative verified count | 5 |

One standard Ubuntu 24.04 job, 30 minutes, pinned official Verus 0.2026.12.27.fb52791, pinned Rust 1.100.1 minimal, exact six installed tool fingerprints. One thread and at most 90 seconds per positive or negative verifier process. No native execution, code generation, Cargo build, proof export or compiler/production changes. The resource gate requires ten GiB free disk, four GiB available RAM, no more than three GiB filesystem growth, and stable Linux cgroup/system OOM counters. No bound relaxation or retry. Only completed exact proof pairs are separately accepted, and any missing/rejected candidate makes the full batch fail. The historical arena 9/1 failure is preserved; its later source includes only the listed proof hints.

A failure prints bounded phase information and the raw digest where available; unknown or unsafe raw text is never uploaded. Only raw exact accepted diagnostics and structured receipts are in the bounded eight MiB artifact. The prior F30 raw replay and synthetic controls validate result parsing only, not these prospective proofs. Inherited count, assumptions and source-only scope remain explicit; real compiler/native/GC/store/allocator/scheduler/IO behavior, real-time interruption and performance remain outside this job.

The workflow is a single main activation on its exact workflow path; the plan contains an inert copy for review. The ordinary workflow and production sources are unchanged.

The first hosted run ([53053740089](https://github.com/mkusaka/igata/actions/runs/53053740089)) stopped before any proof: exact pinned executable version output has two leading spaces before `Version:`. Its 183-byte raw hash matches the independently reconstructed prior actual public version banner. The retry checks the entire exact observed banner, including version/profile/platform/toolchain, instead of the erroneous column-zero regex. All candidate bytes, dependency and note allowlists, proof and mutation gates, original verifier package/component hashes, resource/time limits, and artifact limits remain unchanged. The initial failure is preserved as a distinct receipt.
