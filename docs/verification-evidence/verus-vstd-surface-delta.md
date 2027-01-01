# F06 delta: pinned Verus standard-library surface

**Source audit only; no new solver, build or runtime result.** The existing
[capability inventory](verus-capability-inventory.md), [indexed rows](verus-capability-inventory.json)
and historical integrity [receipt](verus-capability-inventory-check.json)
remain unchanged. This is an additional public-module inventory, not a
claim to enumerate every library function, an independent proof count,
or a feature-coverage percentage.

## Reference and reconciliation

The pinned official commit is [fb5279106582f89d3b3124a4650f55c31780443c](https://github.com/verus-lang/verus/tree/fb5279106582f89d3b3124a4650f55c31780443c).
The following exact source documents were read again; byte counts and
SHA-256 digests matched the indicated bytes. The first two match the
existing inventory:

| Official source at the pinned commit | Bytes | SHA-256 |
| --- | ---: | --- |
| [Guide chapter index](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/docs/guide/src/SUMMARY.md) | 9689 | `05ed59c94e305489677e4ce8aa334fe68d8a2e43828833ed6394e36bdeba787b` |
| [Rust support matrix](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/docs/guide/src/features.md) | 10829 | `37709eaba286362e16eecff6a3176c641923c62d9e8fe0b2f5711155a08fab27` |
| [Previously unindexed spec index operator](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/docs/guide/src/reference-spec-index.md) | 1150 | `88b102838ee1d549f0ef035198965b53fb3e24aba683ac1a1c1554ac28e3a897` |
| [vstd public root](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/vstd.rs) | 5474 | `280f91d43d4c8f0ed703b45b587df6a2007b8dc252710c2e3133bb5e8c1e31ed` |
| [vstd prelude](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/prelude.rs) | 3416 | `5282fb5882fb49bb3d7ef4de20a1720a9c147bafd0b1fac67914287c2c60b85c` |
| [std_specs children](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/std_specs/mod.rs) | 909 | `2ecb5d27e8821e15df387851ef05b9a0b22031a63ef2fddb052cdad0b6408a1d` |
| [Arithmetic children](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/arithmetic/mod.rs) | 145 | `8cec9de0c148c857271d779c1b2ba08130ac2feb58da37615b675940fd87b652` |
| [Contributed exports](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/contrib/mod.rs) | 179 | `3043136aee01b45957be10a1dbe225ed9bf84a3fcf85e2da76bfa8ecb4f5bb5c` |

An independent comparison using a bracket-tolerant link scan recounted
**159 distinct linked guide rows** and 28 unlinked outline entries.
All 158 previously indexed linked positions/page identities and 28
outline positions/labels match. One additional link was omitted by the
earlier census because its label contains nested brackets: line 163,
`Spec index operator []` (`reference-spec-index.md`). The pinned page
defines spec indexing through `spec_index`, with Seq, Map and slice
examples. Classification of this added guide row: related observed
subset (sequence indexing and trusted slice contracts) but
capability-wide coverage unconfirmed, especially Map and user-defined
index resolution. Preserve the earlier inventory and its historical
receipt as-is; the corrected source count is a delta, not an additional
verified obligation. All 100 ordinary Rust support rows still match
the recorded line/tier positions (62 supported, 23 partial, 12
unsupported, three vstd alternatives). Those are upstream
documentation rows, not Igata proofs. The existing F06 profiles already
distinguish observed subset, applicable-open, trusted, model-only,
unsupported and no-target dispositions. For example, they attest
specific contracts, induction/rank, ghost/finite iteration, quantified
and extensional sequence reasoning, triggers and existential choice,
opaque/reveal, bit-vector, nonlinear arithmetic, compute-only and a
source-free compiled proof client. This does not attest all variants of
those capabilities. Tracked ownership, specific map/set reasoning,
explicit broadcast/multi-trigger use, calculation and ring tactics,
trait/closure contracts, annotation extensions and full Cargo-Verus
integration have no corresponding complete coverage in that inventory.

## vstd module-level delta

The exact 55 public root module declarations, 33 public std_specs child
module declarations and six public arithmetic child declarations are
each included below once. These are API-surface inventory counts only.
Feature-gated modules retain upstream cfg restrictions (for example
alloc/std, verus_keep_ghost, and not verus_verify_core); a declaration
does not establish availability in every build. The default
`group_vstd_default` broadcasts many axioms on import (vstd.rs lines
114-167); import or ambient availability does **not** show that an Igata
obligation used a specific module, verified its implementation, or
proved an entire category.

| Public vstd root disposition | Modules | Exact module names |
| --- | ---: | --- |
| Observed subset / trusted contract use | 6 | `prelude`, `seq`, `view`, `array`, `slice`, `std_specs` |
| Related mathematical/mode evidence; specific module use unconfirmed | 14 | `arithmetic`, `bits`, `bytes`, `compute`, `endian`, `math`, `modes`, `wrapping`, `float`, `string`, `utf8`, `seq_lib`, `pervasive`, `mut_ref` |
| Applicable-open abstract structures | 16 | `map`, `map_lib`, `set`, `set_lib`, `imap`, `imap_lib`, `iset`, `iset_lib`, `multiset`, `multiset_lib`, `hash_map`, `hash_set`, `predicate`, `relations`, `laws_cmp`, `laws_eq` |
| Applicable-open proof authoring/higher-order | 3 | `calc_macro`, `contrib`, `function` |
| Related models only or open ownership/temporal | 13 | `atomic`, `atomic_ghost`, `cell`, `future`, `invariant`, `logatom`, `proph`, `resource`, `rwlock`, `shared`, `thread`, `tokens`, `state_machine_internal` |
| No named safe implementation target | 3 | `layout`, `raw_ptr`, `simple_pptr` |

The observed subset refers to the typed sequence/store and ghost/view
proofs, actual narrow slice/array contract and finite-iterator evidence
already cited in the F06 ledger. A trusted vstd specification remains
part of the TCB, not a verification of Rust or vstd itself. Mathematical
float/Unicode/wrapping/bits proofs and actual modeled mutable-reference
use are related evidence, not a positive native library or hardware
claim. The abstract wait protocol and finite Loom schedule search are
not a native synchronization, cancellation, or temporal refinement.
Where the ledger does not bind a particular module's use to an accepted
proof, it is recorded as unconfirmed/open, not declared unused.

| Public std_specs child disposition | Modules | Exact module names |
| --- | ---: | --- |
| Observed trusted contract subset | 3 | `array`, `slice`, `iter` |
| Related ordinary shape; specific module use unconfirmed | 12 | `bits`, `borrow`, `cmp`, `convert`, `control_flow`, `core`, `num`, `ops`, `option`, `range`, `result`, `vec` |
| Applicable-open or concrete boundary needed | 10 | `alloc`, `ascii`, `char`, `clone`, `default`, `btree`, `hash`, `vecdeque`, `smart_ptrs`, `nonzero` |
| No current attested target or deferred native boundary | 8 | `atomic`, `fmt`, `manually_drop`, `maybe_uninit`, `pin`, `ptr`, `process`, `task` |

The six arithmetic children `div_mod`, `logarithm`, `mul`, `overflow`, `power`, `power2` are potentially relevant
to a concrete obligation, but existing proof-mode arithmetic successes
do not establish use of each separate library module. In contributed
extensions, the exact exports are `auto_spec`, `make_spec_type`,
`self_view`, `set_build`, `set_build_debug`, and module `exec_spec`.
The current narrow typed-IR annotation overlays and compiled metadata
client do not establish use or general correctness of those extensions.

## Scope-driven next work

- In a new scoped pure arithmetic/lane/bit proof where it genuinely
  simplifies the argument, assess calculation, power-of-two/div-mod
  lemmas and explicit reusable broadcast or spec-closure contracts.
  Keep existing frozen proof/negative inputs immutable; record an
  actual new qualification before promotion.
- For an established polynomial arithmetic obligation, evaluate the
  official integer-ring tactic and Singular requirement separately
  from default SMT/nonlinear reasoning. Do not credit installed
  tooling or change acceptance gates on timeout.
- For a concrete later data-structure or callable-library obligation,
  assess Map/Set and immutable/infinite/multiset models, trait and
  closure contracts, and automatic-spec extensions against precisely
  named evidence. No generic compiler proof follows from tool support.
- Keep existing ownership/temporal and other deferred native
  boundaries unproved until separately scoped refinement evidence;
  do not introduce unsafe machinery or rewrite production code merely
  to exercise a feature. Verus-TLA, Kani and Loom evidence remains
  method-specific, historical and non-additive.

No executable source probe, verifier invocation, dependency setup, code change or
workflow activation was performed for this additional census.
