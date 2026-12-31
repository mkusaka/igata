# A generated bounded-slice precondition reused by a source-free caller

The [automatic adapter](generate_w03_number.py) accepts the exact retained historical component identified by the [numeric-helper proof](w03_number.md), its complete emitted-file inventory, separately pinned ordinary lock/driver, and the approved mathematical definitions. It parses a borrowed byte slice, a zero-initialized fixed array, a prefix copy using the input length, and an unsigned little-endian return. It derives the `len <= 8` precondition from the actual array capacity and return width, inserts the independent zero-extension result contract, and calls a proven Vstd-to-mathematical conversion lemma. Removing these annotations reproduces the exact 150 emitted bytes. Unsupported shapes and identities are rejected; the executable was not changed to suit the proof.

The [separate consumer](w03_number_sidecar_consumer.rs) guards an arbitrary slice before calling the exported function and proves the exact output or absence of a value. It also derives the numeric result from four arbitrary input bytes. The [negative client](w03_number_sidecar_consumer_negative.rs) omits the guard on an arbitrary slice or asserts the wrong byte order. Their expected diagnostics are different: one prerequisite failure at the call site, one result postcondition failure.

Verify with the pinned Verus 0.2026.12.27.fb52791. Set `S` to this repository's verification directory, `V` to the absolute verifier, `G` to the exact historical guest, and `W` to an empty directory outside it. Use Bash and stop if the producer fails:

```bash
set -e
python3 -B "$S/generate_w03_number.py" generate "$G" \
  943253157cbff5f8e8e0bf84568079f8132f766413b5d19105ec4afe0e3d7e84 "$W/provider"
mkdir "$W/number-side-consumer"
name=igata_w03_number_proof
(cd "$W/provider" && "$V" --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 \
  --crate-name "$name" --export "../number-side-consumer/$name.vir" --compile -C debuginfo=0 \
  -o "../number-side-consumer/lib$name.rlib" producer.rs)
identity=$(python3 -B "$S/generate_w03_number.py" seal "$W/provider" "$W/number-side-consumer" "$W/manifest.json")
python3 -B "$S/generate_w03_number.py" controls "$G" "$W/manifest.json" "$identity" "$W/number-side-consumer"
python3 -B "$S/generate_w03_number.py" prepare-consumer "$W/number-side-consumer" "$W/manifest.json" "$identity"
flags=(--crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 -L dependency=. \
  --import "$name=$name.vir" --extern "$name=lib$name.rlib")
(cd "$W/number-side-consumer" && "$V" "${flags[@]}" w03_number_sidecar_consumer.rs)
# Expected exit 1 with only the specified prerequisite and postcondition failures:
(cd "$W/number-side-consumer" && "$V" "${flags[@]}" w03_number_sidecar_consumer_negative.rs)
```

The [receipt](w03_number_sidecar_evidence.json) separates the initial failed provider from the successful verified provider and clients. A failed invocation produced a partial .vir: its existence is **not** evidence of verification, and it was never sealed or imported. Only the fresh successful run's two artifacts and the two clients were present during consumption. Eleven controls probe source identity, capacity, padding, byte order, shape and package inventory. Digests identify bytes, not publisher signatures.

This is a check of one historical helper profile, not arbitrary source inference or a second independent guest. It proves neither that every native caller satisfies the precondition nor equivalence of the entire component. No ordinary Cargo dependency or runtime check was added; the guarded example is separate proof-client code.
