# Post-tested contiguous byte fill in the Wasm source

The [original WAT](../tests/fixtures/contiguous.wat) exports `fill(d, byte, n, unit)`. It writes one byte at the current address **before** decrementing `n` and testing the backedge. In particular, an initial count of zero is not a zero-trip loop: the first in-bounds store happens, then the counter becomes `0xffff_ffff`; an out-of-bounds first address traps before writing anything.

[The decoder check](check_wasm_contiguous_fill.py) extracts the exact source range and checks the types, local names/indices, 8-bit memory32 store and branch label against the independently interpreted 14 instructions. It rejects changes to the store width, operand order, stride, loop form, branch and stack behavior. [The proof](wasm_contiguous_fill.rs) covers the low eight bits of every stored word, arbitrary initial globals/memories, wraparound arithmetic for a single iteration, falling through or taking the backedge, and the first trapping store.

For the multi-iteration theorem, every counted successful write must fit memory, the counter must not have already exited, and the next destination address must not wrap u32. Under those conditions the exact modified range is `[d,d+k)`; neighboring bytes, other memories and globals preserve their entry values. If the next destination is exactly one past memory, the first failing store preserves the **already updated** memory. A valid concrete witness fills the second byte of a two-byte memory from `0x1234`, then traps on the next iteration with `0x34` still present. [Deliberately false clients](wasm_contiguous_fill_negative.rs) distinguish a pretested loop, rollback, high-byte selection, neighbor corruption and a spurious backedge.

No native guest is generated or executed. This is neither verification of the production bulk batching optimization nor proof of host runtime fuel/checkpoint behavior. The nonwrap theorem does not describe a full u32 address cycle.

```sh
python3 -B check_wasm_contiguous_fill.py
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 wasm_contiguous_fill.rs
verus --crate-type lib --num-threads 1 --no-cheating --multiple-errors 10 wasm_contiguous_fill_negative.rs
```

Actual pinned source verification: 176 verified / 0 errors; negative graph 176 verified / 5 errors, all at intended postconditions. The initial 175 / 1 run was kept and not treated as success. See the [full receipt](wasm_contiguous_fill_evidence.json).
