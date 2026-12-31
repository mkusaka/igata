# Initial diagnostic attempt: validation failed

All six actual production output-tree references matched. The first
diagnostic B1 full-module run also generated the matching tree before
summary validation, but its 35 retained procfs snapshots include:

- after_lower_batch, batch 0: VmHWM 7652 KiB, VmRSS 7652 KiB.
- after_emit_batch, batch 0: VmHWM 7456 KiB, VmRSS 7456 KiB.

The original driver incorrectly asserted that sampled procfs VmHWM
must be monotonically nondecreasing, and exited 1. No completed
diagnostic summary run was recorded. This was a measurement validation
failure, not a failed generated compiler output or a successful full
phase experiment. The raw 35 events, reference trees, metadata and
schedule are preserved here. The later independent full rerun uses
the same diagnostic executable and schedule, records every decrease
instead of imposing a false invariant, and captures the instrumented
process's wait4 peak separately. Neither diagnostic is an official
benchmark or adoption result.
