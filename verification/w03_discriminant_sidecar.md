# A generated W03 helper contract reused without producer source

For one [pinned historical component emission](w03_discriminant.md), the [generator](generate_w03_discriminant.py) reads the **actual emitted Rust**, checks the complete 11-file emitted inventory and the two separately pinned downstream inputs, and parses one whole function. It recognizes a `usize -> usize` helper with two ordered count comparisons and three tag-width returns. It inserts a named return, `requires true` (no restriction on the input) and an independently specified capacity postcondition. Removing those ghost additions restores the original function exactly. The policy does not infer a new “correct” bound if the observed code changes. Unknown shapes or identities are rejected before creating output.

The generated verification-only producer exposes a checked call and a classification lemma. The [separate consumer](w03_discriminant_sidecar_consumer.rs) imports their contracts from exported Verus/Rust artifacts; it has **no producer source module**. It proves the client-facing threshold result for arbitrary input and checks a pair of boundary calls. A [false client contract](w03_discriminant_sidecar_consumer_negative.rs) is rejected at the expected return postcondition with the same artifacts.

The [actual receipt](w03_discriminant_sidecar_evidence.json) records **3/0 for the generated producer**, **2/0 for the source-free consumer**, and **0/1** (expected postcondition, exit 1) for the negative client. The source-free working directory contained only the .vir, .rlib and those two client files, with identical bytes before and after verification. These artifacts rely on the pinned Verus/Rust/Vstd toolchain; a manifest digest is an identity, **not a signature**. Trust that digest through an independent trusted channel when receiving a bundle.

## Reproduce offline

Use the pinned Verus 0.2026.12.27.fb52791. In the following Bash commands, `V` is the absolute path to that verifier, `S` is the absolute path to this repository's `verification` directory, `G` is the exact retained historical generated guest (including pinned Cargo.lock and ordinary driver), and `W` is an empty working directory outside the guest. A different or newly built guest does not silently substitute.

```bash
python3 -B "$S/generate_w03_discriminant.py" --guest "$G" \
  --expected-lib-sha256 943253157cbff5f8e8e0bf84568079f8132f766413b5d19105ec4afe0e3d7e84 \
  --out "$W/producer"
(cd "$W/producer" && "$V" --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 \
  --crate-name igata_w03_tag_proof --export igata_w03_tag_proof.vir --compile -C debuginfo=0 \
  -o libigata_w03_tag_proof.rlib producer.rs)
identity=$(python3 -B "$S/bundle_w03_discriminant.py" pack "$W/producer" "$W/bundle")
python3 -B "$S/bundle_w03_discriminant.py" hydrate "$W/bundle" "$identity" "$W/client"
python3 -B "$S/test_w03_discriminant_generator.py" --guest "$G" --bundle "$W/bundle" \
  --identity "$identity" --scratch-parent "$W"
flags=(--crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 -L dependency=. \
  --import igata_w03_tag_proof=igata_w03_tag_proof.vir \
  --extern igata_w03_tag_proof=libigata_w03_tag_proof.rlib)
(cd "$W/client" && "$V" "${flags[@]}" w03_discriminant_sidecar_consumer.rs)
# Expected exit 1, exactly one postcondition failure in the deliberately false client:
(cd "$W/client" && "$V" "${flags[@]}" w03_discriminant_sidecar_consumer_negative.rs)
```

There are ten fail-closed negative controls: stale emission identity, changed argument type, extra body statement, altered threshold, extra function, different identifier of otherwise recognized shape, stale package identity, changed VIR, an extra source file in the bundle, and a different producer even when supplied with its own matching digest. The five shape/fragment controls operate on extracted byte strings; they are not five recompiled components.

The ordinary guest's sources, Cargo manifest, build graph and runtime are untouched. The producer wrapper belongs to the separate proof crate, not the ordinary runtime API. This is a narrow annotation and downstream-proof cut: no arbitrary Wasm instruction/CFG conversion, general invariant synthesis, current-compiler regeneration, guest-wide equivalence, runtime integration or new public release is established.
