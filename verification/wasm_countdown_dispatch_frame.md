# Exact raw state on failure for one generated countdown

This proof covers the actual 626-byte body of `f0` from the historical fixed 245-byte countdown WAT (ordinary part `63f3254d…`). It is not the mixed-module [RepeatUntilZero proof](countdown_failure_frame_evidence.json). The [generator](generate_countdown_dispatch_frame.py) binds the exact input, prior origin receipt and production bytes, uses the [derived source roles](wasm_countdown_derived.md) and [verified 247-byte loop fragment](wasm_countdown_batch_fragment.md), and independently checks dispatch PCs 0/4/18/19 and tick costs 4/3/9/1/1. It reuses proof templates, not the result of a different module. Only ghost annotations and named iterator/return syntax are inserted in the actual function; the erasure checks preserve its original bytes.

**Contract.** Entry is PC 0 with four arbitrary raw slots and the historical narrow layout `WIDE=false`. The verifier separately proves a synchronous, fuel-only model of `tick`; it does not verify the native cancellation/deadline/host path or run the guest. Let N be the low u32 of entry slot 0 and F the entry fuel. For F<4 the function returns FuelExhausted with all raw slots and fuel unchanged. Otherwise put k=min(N,⌊(F−4)/12⌋), e=F−4−12k:

| Checkpoint | Residual fuel |
| --- | --- |
| e<3: loop-head charge fails | e |
| k<N and e≥3: body charge fails | e−3 |
| k=N and e∈{3,4}: exit-transfer or return charge fails | 0 |
| k=N and e≥5: success | e−5 |

On failure after entry, slot 0 retains every original bit if k=0 or holds canonical N−k otherwise; slot 1 holds k. When e<3, slot 2 is its original value if k=0, or zero otherwise. When k<N and e≥3 it is zero; if k=N and e=3 it is one; if k=N and e=4 it is k. On success, slots 0–2 all hold N. Slot 3, high slots and modeled memory/globals are preserved. The WAT-inferred invariant and rank attach to the genuine loop; the independent source theorem relates failure after k completed trips to 12k small steps and relates success to the original Wasm result and store. Source step count and guest fuel are different semantics.

**Evidence.** [Positive](wasm_countdown_dispatch_frame.rs): 175 verified / 0 errors. Three deliberately wrong client [postconditions](wasm_countdown_dispatch_frame_negative.rs) about early budget, truncated high half and exit slot were rejected at their exact spans (175 verified / 3 errors). The [receipt](wasm_countdown_dispatch_frame_evidence.json) contains raw outputs and seven independent schedule/layout refusal controls. Shared source obligations and earlier historical ordinary tests were not counted as new tests. No ordinary Cargo dependency or guest source changed.

Use `generate_countdown_dispatch_frame.py --wat <actual-input> --part <actual-part> --origin-receipt <original-receipt> --source-dir verification`, also with `--negative`. Without `--write` the generator only reads and reports hashes. Run pinned Verus on each source separately, `--crate-type lib --num-threads 1 --no-cheating --multiple-errors 10`. Missing original bytes are not reconstructed. This establishes neither whole-compiler correctness nor arbitrary real-time interruption equivalence.
