# Independent IEEE roundTiesToEven result relation

The proof-only rounding relation compares exact rational magnitudes in units of the minimum subnormal, using an unbounded integer numerator and positive denominator. The [WebAssembly numerical specification](https://webassembly.github.io/spec/core/exec/numerics.html) defines the nearest representable value and ties to even. The independent relation explicitly requires the candidate's distance to be no greater than the distance to every finite representable magnitude. A distinct equal-distance magnitude requires an even low significand bit. The required output sign, including underflow to zero, is tracked separately. Infinity starts at MAX + half of its ulp, not merely above MAX.

Actual Verus obligations establish:

- The largest finite binary32/binary64 encodings and their exact mathematical magnitudes and ulps; every finite encoding has magnitude at most MAX.
- An exactly representable rational magnitude with the matching sign rounds to that encoding, uniquely, for every positive rational denominator. Exact zero retains its sign.
- Half of the minimum subnormal rounds to zero (same sign), not the odd subnormal. The midpoint between subnormal magnitudes 1 and 2 admits even magnitude 2 and rejects odd magnitude 1, for both formats/signs.
- Exact overflow midpoint rounds to correctly signed infinity; values below that midpoint do not yet overflow. Every exact magnitude at/above MAX but below the overflow midpoint admits the correctly signed finite MAX.

The relation does not assume arbitrary-rational totality or global uniqueness; those remain explicit open theorems. This is not a proof of native IEEE arithmetic, actual lowering, all source arithmetic or floating conversions.

## Actual proof results

Pinned Verus 0.2026.12.27.fb52791, Rust 1.100.1-x86_64-unknown-linux-gnu; commands use `--crate-type lib --num-threads 1 --no-cheating --multiple-errors 10`.

- `wasm_float_rounding.rs`: **370 verified, 0 errors, exit 0** (346 prior independent proof obligations plus 24 current rounding and arithmetic witness obligations).
- `wasm_float_rounding_negative.rs`: **370 verified, 8 errors, exit 1**, with eight exact intended false postconditions and no unrelated errors. Incorrect rounding away from zero and to odd subnormal ties, rejecting an even tie, losing exact zero sign, changing an exactly representable value, premature overflow and selecting/rejecting the wrong midpoint output are rejected.

Exact command, source and dependency hashes and results are in `wasm_float_rounding_evidence.json`. No timeout, unknown, malformed proof, unrelated failure or unproved axiom substitutes for a result. Prior modules are unchanged. No source compiler, runtime or ordinary Cargo dependency changes are made.
