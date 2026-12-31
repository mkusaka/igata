# Scoped DuckDB representative optimization preflight

This isolated workflow compares opt0, opt1 and opt-s with the previous
actual large-code-model/serial-mold settings, same native Rust 1.100.1
and mold 2.30.0, and exact generated source within the preflight. It
does NOT link or execute the giant generated constructor root. The
three actual generated group libraries are group0, group240 and the
largest distinct included-source group. A complete metadata closure
check requires exactly these three groups plus igata-support before
any Cargo library build. All three profile targets are fresh and
separate, and profile/actual archive JSON identities are checked.

The original giant link failed with PC32 signed displacement overflow
in precompiled core/compiler_builtins after large-model generated
crates removed the prior generated GOTPCREL issue. The previous
actual out-of-range span was about 2.51GB; no OOM event occurred.
The preflight records object-member allocated text, rodata and
other allocated file-backed/NOBITS sections, actual archive and raw
relocation digests, time/RSS/cgroup/disk evidence, and a small locked
ordinary constructor host oracle with eight actual tests for each
profile. Only the new scoped preflight path triggers this workflow.
The normal compiler/build defaults and original giant workflow remain
unchanged.

Sample executable text and allocated file-backed ratios <=0.75 for
each group identify preliminary candidates only; these are not a
proof of final PC32 reach or evidence of a successful giant executable.
Any later actual giant retry requires independent explicit decision.
Timeout, resource guard, unknown object/closure/metadata, unexpected
crate/profile or stale Cargo output, tiny oracle failure, or incomplete
receipt is unaccepted. There is no automatic giant retry.

Local evidence: synthetic dependency/selection, artifact/profile,
ELF section parser, environment and resource gates 8/8; static
jactionlint and ghalint passed (shellcheck unavailable on the local
environment). The ELF parser also parsed read-only section dumps
of two already-existing small ordinary generated group0/support
archives. The stricter Hosted disk guard correctly refuses actual
preflight execution on the current local scratch filesystem; the
actual representative optimization builds remain unexecuted.
