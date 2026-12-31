# Abstract immutable slot versions and complete-frame writeback

Given a valid raw-slot frame and at most 16 modeled total pure assignments (literal, copy, low32 modular add, modular64 add), the versioned state starts with immutable input values and a map from slot to version. Each operation reads the current versions, appends a fresh immutable result and changes only its destination version. After every prefix all version reads equal corresponding sequential raw assignments, previous versions remain unchanged and touch history exactly records destinations.

Materializing every touched final slot, including scratch, with untouched input slots preserved, equals the entire sequential raw frame. The concrete overwrite/readback example preserves the old scratch read and the new updated local; a high-upper-bit input to modeled low32 addition truncates as specified. The context token for external fuel/PC/barrier is unchanged by this pure region.

Pinned Verus actual 10/0 and 10/6 exact intended failed postconditions: late alias read, missing scratch writeback, stale new alias, retained upper bits, mutation of immutable older value, changed external PC. Exact sources and raw logs in receipt; unrelated zero.

Future implementation must connect to the exact old **emitted** raw assignment statements, not assume the preexisting optimizer materializes every Wasm scratch write. Actual eligible regions, real source emitter, typed inputs, alias and frame ABI, F02/native/Trap/fuel, actual emitted/compiled artifacts and measured AST/source/RSS/runtime/build performance remain unproved. No runtime/source adoption is implied.
