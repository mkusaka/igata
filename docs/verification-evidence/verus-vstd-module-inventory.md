# Pinned Verus standard-library root (F06)

Source census of [`vstd.rs` at fb527910](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/vstd.rs). Exact file: 5,474 UTF-8 bytes, Git blob `9f02bf2d7069fb7e1db3a764255dcfad752e7658`, SHA-256 `280f91d43d4c8f0ed703b45b587df6a2007b8dc252710c2e3133bb5e8c1e31ed`. The root exposes both proof utilities and specified runtime functionality. A declared module is not a verified Igata obligation.

### All 55 direct public module declarations (lines 41–108)

| At the declaration | Modules |
| --- | --- |
| Unconditional (46) | arithmetic, array, atomic, atomic_ghost, bits, bytes, calc_macro, cell, compute, contrib, endian, float, function, imap, imap_lib, invariant, iset, iset_lib, layout, logatom, map, map_lib, math, modes, multiset, multiset_lib, pervasive, predicate, proph, raw_ptr, relations, resource, rwlock, seq, seq_lib, set, set_lib, shared, slice, state_machine_internal, string, tokens, utf8, view, wrapping, prelude |
| `std` (2) | future, thread |
| Both `alloc` and `std` (2) | hash_map, hash_set |
| `alloc` (1) | simple_pptr |
| `verus_keep_ghost` (4) | laws_cmp, laws_eq, mut_ref, std_specs |

The same root declares 29 constituent groups inside `group_vstd_default` (lines 119–166): 22 unconditional at the group-member level, two outside core verification, four `alloc`, one `alloc+std`. These are groups of lemmas, axioms or specification facts, not 29 independent proofs. Inclusion does not establish which facts any solver query used. This index does not expand submodules or claim whole-library verification.

### Evidence and limits

In Igata tree `711091708761e439e38751df75f29d56c89b68e69c53396ae03f7c4361f198f8`, the 330 tracked `.rs` plus 13 `.rs.in` files under `verification/` outside Kani/Loom explicitly spell `vstd::prelude` in 329 files, `vstd::arithmetic` in 24 (27 occurrences), and `vstd::bytes` in one (two occurrences). This is a line-level source census, not per-query dependency tracking. Short names like `Seq`, reexports, implicit specs and the default group are not counted as explicit module paths. Overlapping files, negatives and templates are not additional verified cases.

* [Hot/cold apportionment](../../verification/hot-cold-math/positive.rs) imports division/remainder lemmas and uses sequences. Its [28/0 and five intended failures](../../verification/hot-cold-math/receipt.json) concern a scheduling model, not the native scheduler.
* [LE number helper](../../verification/w03_number.rs) connects `vstd::bytes` to the independent eight-byte mathematical representation. Its [receipt](../../verification/w03_number_evidence.json) names the trusted slice-copy and `u64::from_le_bytes` specs and records the exact `vstd.vir` and `libvstd.rlib` digests. This is not a proof of Rust core or arbitrary callers.
* Modules such as atomics, locks, threads, raw pointers and allocation have potential applications only when an actual bounded implementation obligation exists. Neither their presence in vstd nor a separate Loom/Verus-TLA model proves Igata's native host. Other modules have no usage claim here. No new solver, feature switch, binary, runtime dependency or ordinary build was introduced.
