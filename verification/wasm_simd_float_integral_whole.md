# Independent SIMD integral rounding whole-vector identity

The source mathematical ceil/floor/trunc/nearest result relation allows multiple ordinary NaN outputs. If the profile is deterministic or all input lanes are non-NaN, each permissible 16-byte vector equals the witness vector, for either f32x4 or f64x2 and each of the four rounding operations. The prior byte/lane extensionality proof is reused verbatim against the same integral model types. The opaque exact pre/post equivalences isolate false control queries without weakening their underlying conditions. A concrete ordinary positive-zero input proves nonvacuity without assuming admissibility.

Pinned Verus: positive 447/0 (prior 434 obligations rechecked), negative 447/4 with exactly four named intended false postconditions (byte, extensionality, deterministic and ordinary whole-vector equality). No timeout or unrelated errors accepted. The duplicated decomposition proof is not a new mathematical claim.

No claim of whole-vector equality for ordinary NaN-input lanes, actual SIMD emit/native runtime behavior, whole machine frame/fuel preservation, or general compiler correctness.
