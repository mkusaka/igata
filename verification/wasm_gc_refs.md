# Independent resolved GC reference projection

For valid resolved object and type identities, this cut distinguishes typed structure/array/eq/any/i31 reference matching, nullable versus nonnullable null and shared versus unshared target qualifiers. Resolved nominal supertype membership is an input, not a proved derivation; unrelated resolved type IDs do not alias merely because their structure shape matches.

For all raw u32 values, i31 construction masks away bit 31, unsigned extraction returns low31, and signed extraction copies bit30 into bit31 with the mathematical modulo-2^32 signed result. Null i31 access traps; ref.test returns an exact boolean word; successful cast preserves the object/i31/null identity and mismatched valid input traps.

Actual standalone Verus **12 verified, 0 errors, exit 0**, strict negative **12 verified, 9 intended false postconditions, exit 1** without unrelated errors. These are 12 new obligations (no earlier Wasm core module is counted). Strict registry minimum for this separate cut is 12 positive and 9 negative obligations. Run verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 verification/wasm_gc_refs.rs, with the corresponding intentionally rejected negative file separately.

This scope projects validated references and resolved types; it does not prove recursive type graph validation, actual heap/object field operations, extern/function reference conversions, shared concurrent runtime behavior or native/compiler refinement. Ordinary Cargo/runtime unchanged.
