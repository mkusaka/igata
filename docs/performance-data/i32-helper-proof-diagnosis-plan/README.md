# Scoped actual i32 proof-only diagnosis

One explicitly approved follow-up standard public Ubuntu 24.04 runner, path
trigger only. Original experiment was run 53015466308 / job 164155432078:
39 successful stage commands, first failure d-proof-i32 exit 1 without a
resource guard, candidate not adopted, later stages not executed. The exact
prior partial stage receipt is pinned here, no earlier artifact bytes accessed.
The first inner cause was not observed. No speculative source/proof/gate
repair, prior failed run replacement, or source performance adoption.

The same immutable baseline and full combined candidate patch/tree are used
as the original, with the same pinned Rust/Cargo, mold and Verus/Rust tools
and locked offline release flags. Only **one fresh candidate compiler** is
built. Exactly the original four-op verify_i32 stage is executed with the
same arguments, proof semantics and all named negative requirements.
Only on a successful exact proof-stage receipt will the same ordinary
check_ordinary_i32 consumer run, with 252 actual cases per op (1008).
The original experiment's C source/optimizer/TLA, normalized workload
and single/split2 common fixture stages are not rerun. No later D stage
is run, no formal performance timing, native Runtime refinement, or adoption
is inferred. The prior terminal failure remains part of the history.

Bounds: one standard job 20 min, inner cumulative 17 min, incremental
scratch <=3 GiB, free >=10 GiB, RAM and known cgroup headroom >=4 GiB,
one fresh compiler target <=256 MiB, jobs1, <=25 MiB evidence artifact.
Retain exact guarded steps, source/build identities and actual small proof
inputs/logs; exclude compilers and caches. On original D child failure,
the optional observer inspects this **future job's own** bounded log and
known proof case names only, emits <=4 KiB of allowlisted classifications,
numeric proof summaries, hashes and known file/function/line, no raw
source/path/free error text. Unknown/missing evidence is not success.
The run remains failed. It is not a retry of any denied operation or access
route. No duplicate trigger. Success reports only the narrow actual proof
and ordinary scope after verified bounded artifact upload.

Synthetic controls use only constructed fake receipts/files; no actual
compiler, solver, network run, or validation result is inferred.
