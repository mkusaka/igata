# Independent Mix loop source model (prospective)

This standalone mathematical scope manually resolves the pinned public
`tests/fixtures/mix.wat` loop to an explicit 15-PC abstract CFG and imports the
exact independent `verification/wasm_semantics.rs` model, not the actual decoder,
emitter, optimizer or runtime. For admitted nonzero unsigned counter n, k <= n,
the proof proposes the exact seed rotation/XOR using the old counter,
multiplication modulo 2^32, local update, decrement and tee, exact backedge or
exit PC, empty stack at each round boundary, and arbitrary model Store
preservation. The final bound 13*n+2 is **source model steps, not fuel**. Counter
zero wraps on its first round; no full zero-counter result theorem is asserted.
No native refinement, validation, production adoption, measured resource cost
or performance claim is included.

Both immutable candidate sources and the exact original independent core and
WAT are pinned. The candidate introduces thirteen named proof functions and
one recursive spec termination query on top of the historical 161 core
obligations: prospective exact 175/0. Nine distinct concretely false
postconditions in the sibling negative source must produce exact 175/9 with
the original strict text checker and exact known names and first ensures
coordinates (column 13). Counts are prospective, not observed in this plan.
The positive invocation must independently pass before any negative invocation.
No added assume, warning/rlimit/unknown diagnostic allowance, note whitelist,
count tolerance, new JSON parser, historical rejected proof retry, or aggregate
gate change is permitted. The original previously accepted textual gate,
resource check and synthetic parser source are byte-identical.

A single new isolated Hosted scope would use an exact baseline checkout for
core/WAT, immutable material and exact tool source identifiers, pinned
Verus 0.2026.12.27.fb52791/Rust 1.100.1, exact bundle, six tool files including
vstd, exact version banner and arguments (--crate-type lib --num-threads 1
--no-cheating --multiple-errors 10). Hard synthetic gate 3/27, guard 1/12,
version 1/8, exact Mix import 1/9 and capture metadata 3/14 are prospective.
Local synthetic tests have not been run; they give no proof credit.

The original standard outer 20 minutes/17-minute guarded work, 3 GiB growth,
10 GiB free, 4 GiB RAM and unchanged OOM counters are retained. Each proof
child has the accepted standalone 90-second cap; admission reserves at least
120 seconds before each, and the positive reserves both possible children plus
30 seconds finalization. No cap is reduced to start. The new bounded merged pipe
capture requires actual complete EOF, exact exit, owned child group quiescence
and a <=256 KiB capture before invoking the unchanged checker. Ambiguity, cap,
timeout, guard, unknown diagnostic, unexpected note or identity change refuses
acceptance. Owned process group supervision is not a claim about arbitrary
escaped descendants; no signal after leader reaping or uncertain ownership.
Cleanup waits are within the original child deadline; on expiry only an
immediate signal to a still verified unreaped group is permitted, and
unobserved exit/quiescence is refused rather than extending the cap.
The original sources, baseline core and WAT, material and tools are checked
before and after actual children. The raw streams are never emitted or saved;
only bounded fixed process, exact digest/size, strict result/name IDs and
guard metadata are returned. Safe per-stage receipts are sealed and read back
in the owned scratch. An uncredited provisional pair receipt plus last actual
postguard/source/tool/material checks must precede the single final credit
marker. Provider terminal success and actual complete exact marker are
required. No actual invocation, artifact transfer, or publication by this
source-only plan.

The dedicated workflow matches only its own path; it does not register the
candidate in the legacy aggregate or modify any existing path filter.
Ordinary same-ref CI still runs on a substantive main push. This independent
scope carries no credit for previously held/rejected proofs or formal suite.
