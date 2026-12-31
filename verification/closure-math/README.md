# Constructive descending abstract live-version closure

Import the exact prior pure raw-value DAG and full-vs-live frame proof. Given explicit valid version ordinals, strictly prior edges and in-range root set, descending steps expand dependencies of currently live versions. The completed closure retains all roots, stays in range, closes every retained dependency, and does not introduce later ordinals from earlier work. Minimality proves it is a subset of any root-containing closed set. In the concrete chain, the unrelated final version is absent.

Actual pinned single-thread Verus: 12 verified / 0 errors, including 5 unchanged imported obligations and 7 new obligations. Separate negative run 12 verified / 5 errors, exact named postconditions only (incorrect forward pass, missing RHS edge, missing root, inclusion of unrelated version, invalid forward edge). Original raw logs are embedded losslessly.

This is an abstract mathematical theorem, not proof of the actual Python DFS implementation, operand extraction, nested expressions, complete touched-root extraction, generated Rust, compiler/runtime, Trap/fuel/PC, I/O, memory use or performance. No production adoption.
