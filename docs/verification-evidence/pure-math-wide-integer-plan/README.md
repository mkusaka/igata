# Independent wide integer add/sub projection (manual qualification candidate v3)

This is the exact manual qualification candidate, requiring separate review
and actual approval before publication or execution. The candidate admission
flag is true; no compilation, verifier run or accepted proof result is
attached. These files are not ordinary Cargo dependencies or verified proof
registry entries.

The source-derived projection is tied to the
[`I64Add128 | I64Sub128` lowering arm](https://github.com/mkusaka/igata/blob/6dabd763c7ebce097fd9352755ac446e83395db66108cd0e4fc6b6014a99197a/src/lower.rs#L1100-L1110).
The independent reference uses radix 2^64 carry and borrow, comparing that
math to packing two 64-bit limbs, wrapping add/sub, and splitting the
result. The admitted four-slot window has two written slots, with the
surrounding slots unchanged. This is not a proof of real generated Rust,
validated stack depth/local layout, native state, fuel or compiler-wide
refinement.

At least 11 verified units are required for 11 named positive proof
functions; exact verified count is unobserved. Four bit-vector assertions
and two quantified assertions are inventoried separately, not assumed to
be counted one-for-one. Four deliberate false postconditions test omitted
carry, omitted borrow, reversed subtraction operands and reversed result
limbs. The negative library imports the exact positive source (including
its empty main), but defines no separate empty main of its own. This removes
only an unnecessary executable entrypoint, not an obligation or count
requirement; actual verifier accounting is unobserved. The exact pinned
spans, actual nonzero exit and observed count
equal to the strict positive are mandatory. No timeout, unsupported syntax,
warning, recommendation, unknown diagnostic, partial capture, or count
mismatch is success.

The exact approved public generic text gate and resource guard are
unchanged. The 90-second per-proof hard limit includes a two-second cleanup
reservation. Complete bounded pipe EOF, own unreaped group identity and
bounded group census, leader reaping and group absence are required.
Incomplete capture records observed prefix identity, never a complete log.
No detached-process claim.

The future outer envelope requires a continuous monitor and exact monotonic
anchor before either checkout. The runner checks the anchored 17-minute
deadline under a proposed 20-minute provider job, same-device fresh owned
home/cargo/rustup/tmp roots, heartbeat and permanent failure latch. The
known child caps and final reserve total 985 seconds after five new
five-second Rust identity probes, leaving 35 seconds for checkout,
preflight, hashing and rechecks. Insufficient live time refuses without
shortening any cap.

The pinned official Verus URL, archive SHA-256, six required tool hashes,
isolated Rust 1.100.1 and exact version banner remain fixed. The exact
published asset byte count was not observed; this new proposal requires
nonzero actual downloaded bytes within the unchanged hard 512 MiB ceiling,
HTTPS-only redirect and bounded transfer, exact known SHA before extraction,
and recording the observed size/digest. No size is guessed. The strict ZIP
extractor admits only bounded safe regular members and checks declared and
actual sizes, full extracted inventory and file hashes. Actual archive
inventory and extractor acceptance remain unobserved.

Synchronous large hashes are streamed in bounded 4 MiB chunks with current
guard and outer-monitor deadline checks before/after each chunk, plus file
identity/read-count validation. Standard provider tool selections are bound
by observed absolute path digests and executable binary digest/size; the
selected actual Rust compiler, Cargo and canonical sysroot must be under
the fresh pinned Rustup toolchain. The guarded full regular sysroot
inventory is rechecked. Exact provider-tool authenticity and Verus
internal compiler invocation are separate trust boundaries; no kernel
filesystem confinement is claimed.

All synthetic controls are prospective and unexecuted. An externally
pinned core, exact sources and tools, both strict complete outcomes, guarded
receipt and marker readback, separately checked outer monitor final receipt
and provider terminal success are required before accepting a scoped proof
result. No raw logs are emitted. No proof coverage is credited yet.
