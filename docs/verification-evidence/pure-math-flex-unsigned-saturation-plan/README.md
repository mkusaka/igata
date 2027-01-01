# Flexible-vector unsigned saturation: unverified pure source draft

Status: source-only, uncompiled/unproven, zero proof credit. The initial
independent source model and older SIMD lane/narrow/average/conversion
receipts are separate. This draft specifically targets **unsigned
saturating add/sub of 32-bit and 64-bit flexible-vector lanes**, not
standard SIMD intrinsics, FP16, float-to-integer or signed saturation.

Public source baseline [4dbfedda](https://github.com/mkusaka/igata/tree/4dbfedda74fd8fe888b0351cd46c26f3c58f535e5aa383520e0af58bce6720f3).
[src/flex.rs L97-L101](https://github.com/mkusaka/igata/blob/4dbfedda74fd8fe888b0351cd46c26f3c58f535e5aa383520e0af58bce6720f3/src/flex.rs#L97-L101)
admits the relevant two-vector fallback; L201 combines the first input,
L230-L240 combines the second and extracts unsigned
lanes; L258-L285 selects saturating_add/sub, casts to the unsigned
lane type, OR-packs at the original lane offsets and splits the
result into low/high u64. [src/vector.in L2-L4](https://github.com/mkusaka/igata/blob/4dbfedda74fd8fe888b0351cd46c26f3c58f535e5aa383520e0af58bce6720f3/src/vector.in#L2-L4)
joins the two raw halves.

Independent reference: mathematical min(a+b,2^w-1), max(a-b,0),
base-2^w digits, arbitrary packed inputs, exact every-lane readback and
noninterference. The fixed-width source projection encodes the
documented unsigned saturation operation by an explicit guard, not
by an assumption about the executable implementation. Explicit
unrolling only models the fixed lane loop's operation/packing shape.

Four intentionally false claims distinguish wrapping addition (max+1),
wrapping subtraction (0-1), signed-positive maximum mistaken for the
unsigned maximum, and reversed output lanes. Positive/negative .rs.in
are inert source proposals, not registered or executed. Future
qualification requires actual positive verification, exact named
negative failures at the intended spans, strict output/resource and
identity gates and zero credit for warnings/timeouts/other failure.

No actual generated Rust body, native Rust saturation or SIMD
intrinsic, Wasm/draft validator, input stack or other slot frame,
typed state, fuel, runtime, optimization selection or whole compiler
refinement is proved here. No new CI/proof activation.
