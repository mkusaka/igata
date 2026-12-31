# Arbitrary named typed float reinterpret proof attachment

This is a real arbitrary-input binary entry point for a declared narrow
Wasm domain, not a fixed-fixture source substitution or a general
compiler theorem. The decoder independently parses canonical binary
type, function, export and code sections. It admits direct exported
unary functions with exactly local.get 0, one of four correctly typed
f32/i32 or f64/i64 reinterpret opcodes, and End. It rejects extra
sections, instructions, locals, names outside the auditable identifier
subset, malformed types/indexes, duplicates and noncanonical encodings.
The four decoder test groups include adverse type, body, and structure
subcases. Unsupported input returns 2 and explicitly records that
compiler and solver were not invoked. Unsupported generated output
returns 3 and is not a verified artifact. Preparation-only assembles
contracts/mapping but is explicitly prepared_not_verified.

The actual generated export, FUNC, typed wrapper and canonical
dispatcher inventory are checked for every decoded function. Aliases
must refer to a known compatible independently decoded source body;
the actual dispatcher is proved once per distinct canonical target.
Proof metadata, function identities and actual emitted body erasure
bind the result to the source and generated Rust. Verus automatically
attaches the prior actual reinterpret contracts, loop invariants and
exact FloatFrame source-transition obligations to each actual target.

The independent mixed binary fixture includes ReadPayload,
RebuildFloat, ReadDouble, RebuildDouble and PayloadAlias. These map to
four actual dispatchers (PayloadAlias shares f0). The separate
independent FloatBits source proof export completed 307 verified/0
errors. Actual target proofs completed 28 verified/0 errors, eight
exact wrong-result/fuel negative obligations, and five binding controls
(wrong export/FUNC/typed wrapper/extra dispatcher/dedup alias) rejected.
A deliberately unsupported extra instruction returned 2 before invoking
compiler or solver, and preparation-only candidate hashes were equal
to the subsequent actual proof candidates without claiming success.

Separate ordinary locked offline Cargo ran 1,080 native cases (216
each of five actual typed/raw export methods), including signed zero,
NaN payload, high raw f32 bits, fuel/trap and memory/low-high globals.
All passed. Ordinary dependency graph has only consumer and actual
generated guest, with generated source hashes unchanged.
The named proof domain does not establish full compiler correctness,
host polling, cancellation/deadline, linker or Instance refinement.

Reproduce:

    python3 verification/test_typed_float_wasm.py
    python3 verification/test_typed_float_wasm.py --write-fixture <fresh-inputs>
    python3 verification/verify_typed_float.py \
      --input-wasm <fresh-inputs>/reinterpret.wasm \
      --igata-bin <ordinary-compiler> --verus <pinned-verus> \
      --output <fresh-result>
    python3 verification/check_ordinary_typed_float.py <fresh-result>

The fixture hex files and typed_float_initial_evidence.json preserve
the exact input, decoder, generated mapping, proof source/mutation,
independent source export and ordinary result identities.
