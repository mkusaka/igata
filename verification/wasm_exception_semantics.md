# Independent resolved exception dispatch projection

This cut models resolved runtime tag identity separately from signature equality. Handlers are in innermost-first and source-clause order, and the recursive first-match proof excludes any earlier matching clause when a later clause is selected. The target activation, PC, stack base and dynamic handler suffix are already resolved/validated inputs.

The projected catch/catch_ref/catch_all/catch_all_ref results preserve the correct typed scalar payload and exception object identity according to clause kind. Dispatch unwinds the younger frames and preserves all older frames, the store and exception-object sequence. A new throw allocates exactly one object containing the ordered typed i32/i64 payload; throw_ref reuses the existing object. A null exception reference traps distinctly; an unmatched exception is an uncaught exception, not that trap.

Actual Verus **169 verified, 0 errors, exit 0** (161 previous core obligations rechecked, 8 new), strict negative **169 verified, 10 intended false postconditions, exit 1**. The initial negative run also reported an unrelated fixture extraction precondition failure and was rejected. Explicitly proving the same fixture payload sequence valid fixed it without changing any contract or positive source. The final run rejects exact tag/priority/payload/reference/frame/unwind/null/allocation false claims with no unrelated diagnostics.

Run the positive using verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 verification/wasm_exception_semantics.rs. The negative file must fail only at the intended contracts; exact source hashes and command/count evidence are recorded.

The model does not establish actual wasmparser/CFG validation, resolved tag/ref mapping, all Wasm value payload types, native exception handling or full mixed-engine/whole compiler refinement. No ordinary Cargo/runtime source changes.
