# Independent whole-vector SIMD floating uniqueness

For f32x4 or f64x2, every source byte equals its corresponding recovered lane byte. Equality of every decoded lane bit pattern implies equality of the complete 16-byte vector. Combined with the earlier fully verified lane arithmetic relation, this proves whole-vector uniqueness in the deterministic profile, and ordinary when all lane operations have non-NaN outcomes. Ordinary NaN cases remain non-deterministic.

Actual Verus **418 verified, 0 errors, exit 0** (410 prior SIMD float obligations plus eight new). Initial source proof failed three assertion diagnostics in two functions; corrected only multiplication/byte reconstruction proof hints. The separate basic negative file has **418 verified, 3 intended false postconditions, exit 1**, zero unrelated failures: byte recovery, lane extensionality, deterministic whole-vector uniqueness.

The additional ordinary all-non-NaN false negative in the first combined run and a concrete witness retry each hit rlimit. Those runs are not accepted or counted (all three basic controls were independently replayed in the separate file). This does not change the successful general positive theorem. A separate exact logical equivalence wrapper proof and ordinary false control are follow-up, with no success claimed yet. Source/log hashes and both unknown attempts retained in evidence.

Actual native/generated SIMD, full mixed-runtime and whole compiler refinement remain separate. No ordinary Cargo/runtime changes. Registry minimum418 positive/three verified basic negative controls.
