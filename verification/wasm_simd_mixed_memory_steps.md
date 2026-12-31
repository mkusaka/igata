# Independent mixed-prefix SIMD memory projection

Project only the consumed top Int address and optional Vector operand from a typed `MixedMemFrame<O>` to the previously verified unchanged `SimdFrame` memory source semantics. Preserve mixed float and opaque prefix/local values. Lift exact Next, Trap or Invalid; loads preserve Store, stores affect only the prior checked memory/range while preserving other memories and globals, out-of-bounds traps keep the original entire Store. Opaque O is uninterpreted, not a typed reference validation or native Instance/dispatcher frame. No actual native memory, mixed reference validation, resource/fuel mapping, or full compiler refinement proof.

Pinned Verus 199/0 positive (191 prior obligations rechecked, eight observed additions), 199/8 strict named false postconditions. Initial E0608/E0283 type diagnostics were not solver results; only equivalent explicit match and annotated count literal corrected them.
