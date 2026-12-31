# A generated stateful component contract used without producer source

For the same historical guest as [the exact debit proof](w03_debit.md), the [generator](generate_w03_debit.py) reads the real emitted Rust and recognizes a mutable `usize` budget, an independent cost, checked subtraction, a checked error binding, early return, one assignment and unit success. It checks the entire pinned emitted crate, exact supporting declarations and function identity. It inserts an explicit unrestricted precondition and an old/final state-and-result postcondition. Removing only the inserted annotations recovers the actual function. A wrapper and classification lemma expose this contract **only in the proof crate**. Unrecognized inputs are not given guessed contracts.

The [separately verified caller](w03_debit_sidecar_consumer.rs) makes two charges, using the imported contract and lemma without the producer source. If the first fails, the original budget remains. If only the second fails, the **first debit remains applied**. If both succeed, the sum of the charges has been deducted. Both insufficient-budget branches return exactly `ResourceLimitExceeded`. Two [false client contracts](w03_debit_sidecar_consumer_negative.rs) assert the wrong residual state or error variant and are rejected. This is the local component work budget, not Wasm instruction fuel.

The guarded run produced a verified .vir and .rlib directly in the new, independent client directory. The [receipt](w03_debit_sidecar_evidence.json) records producer **8/0**, source-free client **1/0**, false clients **0/2**, and precisely the intended failed postconditions. The directory contained only the two proof artifacts and two client sources during both client runs, with identical hashes before and after. No proof binary is checked in. The expected manifest digest identifies a particular bundle; it is not a signature or substitute for trusting the original verification/toolchain.

From the `verification` directory, set `S=$PWD`, `V` to the absolute pinned Verus executable, `G` to the exact historical guest (including its independently pinned lock and ordinary driver), and `W` to a fresh empty working directory outside the guest. Use Bash:

```bash
python3 -B "$S/generate_w03_debit.py" generate "$G" \
  943253157cbff5f8e8e0bf84568079f8132f766413b5d19105ec4afe0e3d7e84 \
  943d3aac91933ad911dfb4ee7c06e1fb5e0ca7a1a9dccadb66223fb8895e90cc "$W/producer"
mkdir "$W/debit-side-consumer"
name=igata_w03_debit_proof
(cd "$W/producer" && "$V" --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 \
  --crate-name "$name" --export "../debit-side-consumer/$name.vir" --compile -C debuginfo=0 \
  -o "../debit-side-consumer/lib$name.rlib" producer.rs)
identity=$(python3 -B "$S/generate_w03_debit.py" seal "$W/producer" "$W/debit-side-consumer" "$W/manifest.json")
python3 -B "$S/generate_w03_debit.py" controls "$G" "$W/manifest.json" "$identity" "$W/debit-side-consumer"
python3 -B "$S/generate_w03_debit.py" prepare-consumer "$W/debit-side-consumer" "$W/manifest.json" "$identity"
flags=(--crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 -L dependency=. \
  --import "$name=$name.vir" --extern "$name=lib$name.rlib")
(cd "$W/debit-side-consumer" && "$V" "${flags[@]}" w03_debit_sidecar_consumer.rs)
# Expected exit 1, two failed ensures only:
(cd "$W/debit-side-consumer" && "$V" "${flags[@]}" w03_debit_sidecar_consumer_negative.rs)
```

Eleven controls reject two stale emitted hashes, four incompatible state/error shapes, one different fragment of matching shape, and four untrusted package-manifest/inventory cases. Shape controls operate on extracted bytes; package controls use digest/inventory inputs, not modified native binaries. The actual consumer imports the real package. No ordinary source, normal Cargo dependency, guest-wide lowering proof, actual native allocator or new public release is implied.
