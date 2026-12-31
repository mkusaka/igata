# Automatic proof attachment for named unary bitcount modules

`verify_typed_bitcount.py` accepts arbitrary binary Wasm **only** in a
narrow independently decoded domain: one or more exported functions, each
with exactly one typed integer parameter, one local.get 0, one of six
integer bitcount instructions, and End. It rejects other sections, unknown
instructions, mismatched types, extra locals/instructions, noncanonical
ULEB32 encodings, and unsupported export names. The input fixture includes
six distinct canonical operations and an independently validated duplicate
source body with a seventh export alias. A module outside this domain
returns an explicit unsupported receipt before compiler or solver calls.
`--prepare-only` never claims proof completion.

The generated complete export/FUNC table, typed wrappers, alias source
body/type equality, and actual native intrinsic/dispatcher are validated.
The actual contracts, loop invariants, and ghost proofs are generated using
the already verified independent-source/vstd bitcount bridge, and ghost
annotation removal must recover the original dispatcher exactly. Source
proof identity and native deterministic tick-tail/model-store boundaries
are rechecked. Six deliberate mapping changes are rejected before the
solver, and each actual dispatcher undergoes positive verification plus
wrong-value and wrong-fuel proofs that must fail for the expected reason.
The prior evidence records six 31/0 positive verifier outcomes, twelve
30/1 exact intended negatives, four decoder tests, and identical prepared
and actually proved input, generated source, binding and candidate hashes.

The separately executed ordinary Cargo guest/consumer uses only the normal
raw and typed API, including the deduplicated alias. Its independent
bit-by-bit oracle checks 135 raw values, six fuel budgets, two APIs and
seven named functions (11,340 passing cases) with unchanged whole modeled
memory/global/high-global contents. No proof dependency or runtime
annotation is added to ordinary Cargo. These proofs are not whole-program
validation, complete compiler refinement, native cancellation/deadline
polling proof, or evidence for arbitrary unsupported Wasm modules.
