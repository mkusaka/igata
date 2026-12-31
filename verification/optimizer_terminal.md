# Terminal arithmetic reduction: exact equal-operand match and independent literal model

The proof runner pins actual `src/lower/expressions.rs`, independent `wasm_semantics.rs`, the exact arithmetic equal-source match, exact literal match identity and exact `pass` closure. The executable same-value terminal match is preserved byte-for-byte. The actual closure expression `Some(Pass { right, word })` is unchanged; a typed proof signature and proven result contract are inserted around it, and an erasure check recovers the original closure. The admitted parameters are a validated arithmetic opcode offset 0..14, i32/i64 word flag, and **equal source raw operands** (the real caller must independently establish equality).

The exact same-match result is proved source-correct: SUB/XOR return zero, AND/OR preserve the equal value (truncate to the low word for i32). For the separate independent literal rule model, all admitted choices are proved nontrapping and equal to the independent i32/i64 numeric result for arbitrary other raw operands, masked literal and side, including add/sub/mul identities, DIV by +1, signed REM by +/-1, unsigned REM by +1, bitwise zero/all-one rules, effective count zero shifts/rotates and shifting/rotating literal zero. The proof explicitly derives source modular arithmetic and signed/unsigned shift and remainder identities.

**Important boundary:** pinned Verus rejects the actual literal match syntax, reporting that a match arm containing both an or-pattern and a guard is unsupported. The model is independently specified with conditional clauses; it is not a normalized executable fragment counted as actual proof. The actual literal match remains unverified pending a separate exact-body verification backend. The real tag/width/literal extraction, equal-slot version preconditions, full constant fold/term content, trap/effect barrier/callsite and whole compiler refinement are also independent obligations.

Actual Verus 0.2026.12.27.fb52791 / Rust 1.100.1, `--crate-type lib --num-threads 1 --no-cheating --multiple-errors 10`:
- Positive: **178 verified, 0 errors, exit 0** (161 prior independent source obligations and 17 terminal helper/model/actual same-match obligations).
- Actual same-match two separately mutated executable fragments, wrongly returning nonzero for SUB/XOR or returning constant zero for AND/OR: each **177 verified, 1 error, exit 1** on exactly the intended source-result postcondition.
- Independent literal-model eight mutants: **186 verified, 8 errors, exit 1**. Wrong literal-left SUB, signed division by -1, unsigned remainder by all-one, wrong shift mask, AND-all-one/OR-all-one constants, multiplication by one wrong side, and zero shifting by returning the other operand each reject the precisely named proof postcondition. No unrelated diagnostic, timeout or unknown counts as success.

The strict runner pins exact source/body/template/generated-case/raw-log hashes and records actual result counts in `optimizer_terminal_initial_evidence.json`. Reproduce:

```sh
python3 verification/verify_optimizer_terminal.py --verus /path/to/verus --out /fresh/path/terminal
```

The optional guard arguments reserve local disk headroom between cases. The initial execution used isolated tmpfs output. No new assumption or ordinary Cargo/compiler/runtime change is introduced.
