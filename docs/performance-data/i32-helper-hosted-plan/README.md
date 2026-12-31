# Experimental i32.add factoring: actual structural/semantic gate only

This is an inert, reproducible experiment. Do not apply the source patches to main.
One standard public Ubuntu 24.04 job only, main path trigger only, no duplicate
or manual rerun. Baseline 11a0dc7f72857f52fcef4956f937b55cbff9bb74cfd7cadb103689e26cebccba;
candidate and one-line intentional wrong-width control are separate clean checkout
trees derived from that baseline. The precise expected trees, full patches, all
five Wasm inputs, Rust/Cargo 1.101, mold 3.1, official Verus and Rust 1.100.1,
and Verus-TLA source pins are fixed. No product merge or performance adoption.

Bounded resource monitoring: one 75-minute job, internal 68-minute budget,
3 GiB incremental workspace cap, >=10 GiB available FS, >=4 GiB available
RAM (and cgroup headroom when reported), three fresh compiler targets <=256 MiB
each, one Cargo job, artifact <=25 MiB. Ordinary proof consumers are included in
the global scratch bound. All exact raw compiler hashes, source identities,
operational guards, normalized pair manifests, and small proof artifacts are
preserved without raw large workload output trees or compiler binaries.
Compact success records are <=4 KiB per line, only after all semantic gates and
bounded uploaded artifact. A failure is not a pass and never authorizes a rerun.

The scope includes:

- Source-linked helper 182/0 and exactly three intended wrong-width, wrong-op,
  and wrong-operand rejections. Seven actual source-specific optimizer replays
  and three actual worker/reply/wait source-pinned temporal replays.
- Fresh baseline/candidate/width-mutant ordinary release compiler builds.
- Actual ten full/entry-filtered generation pairs: complete unsharded structural
  normalization to baseline exact flattened bytes and non-Rust files;
  original raw Rust byte counts and hashes, not time/RSS/compile performance.
  No identical raw output tree is expected for a helper factoring change.
- Actual shared ordinary single and split2 fixture, 5,328 cases per layout per
  positive arm, identical ordered 6,048 fuel/trap observations per layout.
  Actual three direct helper values distinguish the width mutant from the
  positive helper. Sharded proof is limited to actual fixture binding/body
  correspondence and ordinary execution, not universal sharded equivalence.
- Nine actual emitted proof stages and seven ordinary replay stages: i32
  (add,mul,and,rotl), countdown, typed control, countdown failure and frame,
  downstream chain, memory, memory helpers, typed scalar. New helper exact
  extraction from actual emitted runtime/caller plus strict wrong helper width
  mutation, caller value/fuel controls, actual artifact identity checks.
  All prior runners' narrower verification scopes and limitations retained.

Excluded/unexecuted: aggregate proof suite, Kani, optional typed-scalar sidecar,
native ASM or runtime/compile/generation timing, all formal performance targets,
whole-program/native runtime/sharded refinement. No claims of these are inferred.
Earlier source proof or synthetic tests alone are not evidence of successful
Hosted actual generated artifact execution. No threshold change; initial and
long-term performance goals remain outstanding. No acceptance until separate
future approved normal-performance and broader proof gates.

The synthetic wrapper completion gate checks fixture receipt shapes, hash binding,
explicit false success rejection, and compact output bounds; it invokes no
compiler/solver/network. Existing independent exact source proof and synthetic
normalizer receipts are distinct historical evidence. Candidate patch contains
previous source proof receipts but the wrapper requires fresh output roots and
replays all selected actual proof stages. No historical log substitutes for a
fresh stage result.
