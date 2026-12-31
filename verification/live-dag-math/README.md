# Abstract live-version DAG proof (independent mathematical scope)

Each immutable definition is an initial raw input, literal, copy, low-32 or full-64 wrapping addition. All dependencies must have strictly smaller version ordinals. A supplied live set is dependency-closed; every supplied final root, including scratch destinations, must be live. The prefix induction proves the sparse evaluator has exactly the full evaluator's values at all live versions and no saved value at dead versions. The final-root materializer returns the same whole frame under the explicit root-map premises. The live set need not be minimal.

Actual one-thread pinned Verus: positive 5 verified / 0 errors; negative 5 verified / 5 errors, exact named missing dependency, missing root, late version, wrong width, and missing scratch postcondition failures only. Original logs are embedded losslessly in the JSON receipt. No assumptions or runtime/production code changes.

This is not proof of actual version extraction/liveness, final-root coverage extraction, nested Rust RHS mapping, compiler emission, observation/Trap/fuel/PC, native/runtime behaviour, I/O, memory use or performance. The separate output-neutral observer experiment does not adopt an SSA implementation.
