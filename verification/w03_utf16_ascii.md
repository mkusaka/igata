# W03: UTF-16LE ASCII fast-path predicate

The later component [runtime template](../src/component/runtime.in) checks eight bytes at a time using `0xff80_ff80_ff80_ff80`, checks remaining 16-bit units against 128, and extracts the low byte of each unit. The [independent mathematical proof](w03_utf16_ascii.rs) models this on **even-length** little-endian input. The mask accepts a four-unit block exactly when every unit is below 128. The chunk-plus-tail test agrees with checking each unit, and on its accepted inputs the ordered low bytes give exactly the scalar sequence returned by the [strict UTF-16LE model](w03_utf16le_stream.md). A rejected shortcut can still be valid non-ASCII text.

[Four false claims](w03_utf16_ascii_negative.rs) concern the last lane’s high bit, the unprocessed-tail mistake, reversed byte order, and treating non-ASCII as invalid UTF-16. Positive **42/0** includes 34 prior obligations. The final negative is **42/4**, only the named postconditions. An earlier run also failed an assertion in the non-ASCII witness and was not accepted; the [receipt](w03_utf16_ascii_evidence.json) preserves the original diagnostic output and the reversible source difference.

```sh
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_utf16_ascii.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 w03_utf16_ascii_negative.rs
```

The exact template predicates are source anchors, not a verification of native iterator/chunk collection, Rust UTF constructors, compiler code generation or an emitted guest’s full decoder. No claim about real odd-length inputs is made. The [historical generated string arm differs](w03_string_lift.md); ordinary Cargo is unchanged.
