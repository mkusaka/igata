# Retained generated-part lexical helper census

Read-only actual scan completed in 0.926 s wall / 0.960 s CPU (no new generation or writes). All five retained C09 part-byte sums matched the previously published deterministic-generation evidence. The raw observed aggregate JSON line, exact receipt identities and a path-parameterized reproduction of the same lexical scan are retained; the portable recipe was not separately rerun.

The matcher considers named wrapping add/sub/mul/shl/shr and rotate method markers inside already generated Rust parts, balanced parenthesis operands within the bounded scan, expected signedness/width casts on both operands, and exact return cast shell. It rejects unmatched markers, and computes gross old-shell-minus-hypothetical-helper-shell byte savings with operands unchanged. No actual AST validation, helper definitions/overlap accounting, or proof of provenance from deferred lowering is implied.

| Workload | Gross all matched bytes | Gross excluding i32.add | G/R original A long source gap |
|---|---:|---:|---:|
| MicroPython | 308,068 | 79,885 | 1,291,367 |
| QuickJS | 990,040 | 456,095 | 934,471 |
| Graphviz | 887,381 | 289,197 | 0 |
| SQLite | 608,115 | 228,270 | 1,329,224 |
| Lua | 406,145 | 139,805 | 0 |

The actual helper G/R call counts and this lexical i32.add count differ on MicroPython, QuickJS and Graphviz; SQLite and Lua match. Thus lexical candidates are not actual deferred helper call sites. Even optimistic gross method-shell shortening is far below the MicroPython and SQLite long-term source gaps. QuickJS is uncertain after definitions, overlap and semantic eligibility. Broader structural source-emission mechanisms need independent actual verification; do not adopt a helper family from this census or treat it as a timing/RSS observation.
