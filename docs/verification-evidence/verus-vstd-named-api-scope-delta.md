# F06 delta: named vstd API scope

**Public source census only; zero new proof, compilation, or runtime results.**
This supplements the [module surface census](verus-vstd-surface-delta.md),
[capability inventory](verus-capability-inventory.md) and
[proof-stage audit](verus-proof-coverage-stage-audit-2027-01-02.md).
It selects relevant named families, not every vstd function, every
feature combination or a coverage percentage. Existing evidence stays
unchanged.

## Exact official reference

The pinned upstream revision is [fb5279106582f89d3b3124a4650f55c31780443c](https://github.com/verus-lang/verus/tree/fb5279106582f89d3b3124a4650f55c31780443c).
The following complete public UTF-8 source files were read at that
revision; byte counts and SHA-256 bind this API audit.

| Official vstd source | Bytes | SHA-256 |
| --- | ---: | --- |
| [seq.rs](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/seq.rs) | 61796 | `7353b33b0d24c9220bc133a7605fb3a9f2a1e5702122f430827a544b463b8c73` |
| [seq_lib.rs](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/seq_lib.rs) | 142568 | `bfb42ba50e2cece726f775f03ba020d26c63ade01ac10b16c51af737b691e1d2` |
| [map.rs](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/map.rs) | 18253 | `c6a1c1219411c64abc68b1b22788842c9f1ea50bbfbd344376599e7128539609` |
| [map_lib.rs](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/map_lib.rs) | 29851 | `9629524dfdfad48c591ad05531e00a367948001dd4ebd090fde3a78f3a554efa` |
| [set.rs](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/set.rs) | 20299 | `dc12382eb7ebb7d2d0387fbf7149ae8418d40b696b1043b33de41734fe3a75dc` |
| [set_lib.rs](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/set_lib.rs) | 55155 | `f7344268af23753da510aca46f2e1bc50a43cba9166a02f2b1e248185b7e1adb` |
| [iset.rs](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/iset.rs) | 34731 | `33c1c604c5e3c2757d42b3d0c2c472633a4b9ab3f831cb8447be64fa0643c031` |
| [imap.rs](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/imap.rs) | 17589 | `965511752af813a98733fd94d56a134f401b9ab494edea2bbc02443038680c52` |
| [arithmetic/div_mod.rs](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/arithmetic/div_mod.rs) | 51552 | `634a74f087234a9774e343935572245b6fc84afd97cbb11d8328ec7196434b0c` |
| [arithmetic/power.rs](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/arithmetic/power.rs) | 17392 | `cd00b1318597a0d60685f714ac4eb0c24ce9cf7bcf65520fb756de6a2dc259f7` |
| [arithmetic/power2.rs](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/arithmetic/power2.rs) | 9981 | `eca370c56035871711f0967b7211c5fe35a42cfd6d7fb2aae47a8ab1b683422c` |
| [arithmetic/mul.rs](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/arithmetic/mul.rs) | 15541 | `5e70abd01449b207f358ec69e6f83760ccfc2fa32aa08d32ca168db53ec5ca04` |
| [arithmetic/logarithm.rs](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/arithmetic/logarithm.rs) | 4927 | `b27f12aba5351402ae458793912887a966a882eb6943439ce1dd57d20646fdc4` |
| [arithmetic/overflow.rs](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/vstd/arithmetic/overflow.rs) | 12403 | `f5316a606c7bc5e756b7883cc0833066a0b39288e597b25d787c5725b202efeb` |

## Observed subset versus named dependencies

At Igata [`1a3e144e82fab2b613466b7373b3972f96b0a3ea70c916ebcb180cd502da0b17`](https://github.com/mkusaka/igata/tree/1a3e144e82fab2b613466b7373b3972f96b0a3ea70c916ebcb180cd502da0b17),
the public formal-verification and execution-status ledgers, F06
inventory/profile dispositions, module surface delta and stage audit
attest specific sequence indexing and views, typed state/frame
reasoning, quantified byte equality and extensionality, trusted
array/slice/iterator contracts and arithmetic, bit-vector, nonlinear
and compute-only proof modes. This is consistent with profiles B,
C and D, A's admitted integer/countdown model, and CPU's ground
arithmetic. The named syntax or operation and the exact observed
library-lemma dependency are distinct.

No exact invocation receipt for the particular named
`lemma_seq_*`, `lemma_map_*`, `lemma_set_*`,
`lemma_fundamental_div_mod` or `lemma_pow2_*` families below
was established by these public ledgers. Mark direct use
**unconfirmed**, not **unused**. In particular, default broadcasts
and an import are not proof that a named lemma discharged a specific
obligation. No additional historical proof source, held sidecar,
artifact or log was inspected.

## Sequence families: related observed operations; exact use unconfirmed

- `seq.rs` lines 942-1117 define the finite sequence core:
  `empty`, `new`, `len`, `index`, `spec_index`, `push`,
  `update`, `subrange`, `take`, `skip` and `add`.
  Index and subrange use require established bounds; an invalid
  spec index is arbitrary, not a Wasm trap or proof of native safety.
- Lines 1634-1651 identify `lemma_seq_ext_equal`, equivalence
  by equal length and equal values at every in-range index.
  The older `axiom_seq_ext_equal` name is a deprecated proof wrapper
  around that lemma in the pinned source. This API relation can serve
  a future admitted state/frame obligation, but no independent vstd
  re-verification or new Igata obligation occurred.
- `seq_lib.rs` lines 207-302 expose predicate filtering and its
  length, element and concatenation lemmas; 801-814 give
  `to_multiset` and its guarantees; 924-1044 expose ordered
  `fold_left`, `fold_right` and split lemmas. Lines 1307 and
  1341 give set-cardinality and no-duplicate cardinality lemmas.
  Their relationships may be useful for independently specified
  frame, layout or finite collection properties. The existing
  mathematical sequence/filter evidence does not establish use
  of each of these APIs.

## Map and set families: applicable-open

- `map.rs` lines 56-108 define `dom`, `index`, `new`,
  `spec_index`, `insert`, `remove` and `len`.
  The key must be in the domain before interpreting its value.
  Domain and update rules at 268, 276, 286, 295 and 306 and
  equality rules at 314/325 distinguish keys, noninterference
  and extensional equality (same domain and values). The
  `map_lib.rs` functions `submap_of` (109),
  `union_prefer_right` (132), `lemma_union_dom` (758),
  `lemma_disjoint_union_size` (766) and
  `lemma_submap_of_trans` (790) refine those relations.
- `set.rs` lines 147-255 define membership, subset,
  insert/remove, union/intersection/difference, cardinality and
  disjointness. `axiom_set_ext_equal` (262) states equality
  by equivalent membership, and `lemma_set_insert_len` (504)
  and `lemma_set_remove_len` (519) handle cardinality changes.
  `set_lib.rs` lines 989, 1031, 1047, 1058 and 1258 expose
  `lemma_len_union`, `lemma_len_intersect`, `lemma_len_subset`,
  `lemma_len_difference` and `lemma_set_disjoint_lens`.
- **Exact finite/infinite boundary:** at this upstream revision
  `Set::finite` (226-230) is deprecated and always true.
  `ISet::finite` (iset.rs 171) is nontrivial; its conversion
  `to_set` (180) requires that finite-domain condition in the
  recommendation, and `ISet::len` is meaningful only when
  finite (187-190). `IMap::dom` returns ISet (imap.rs 54).
  Finite cardinality of an abstract infinite domain must not
  be presumed.
- **TCB:** `map.rs` declares `axiom_map_ext_equal` and
  off-key update axioms; `set.rs` identifies Set as external
  and its extensionality definition explicitly contains
  upstream `admit()` (262-275). These upstream specifications
  are trusted boundaries, not new unchecked user assumptions
  or proof of the native container implementation. No proof can
  be credited merely by importing a trusted contract.

These families have potential for a concrete later independently
scoped finite mapping, frame or collection obligation. The old
F06 map/set and ownership/tooling dispositions remain open; no
optimizer, container, resource or native refinement is inferred.

## Arithmetic families: related mathematical evidence, exact use unconfirmed

- `arithmetic/div_mod.rs` lines 22/37 define `rust_div` and
  `rust_rem`. `lemma_fundamental_div_mod` (519) relates
  quotient, divisor and remainder; its converse forms (1339,
  1355, 1371) require the specified remainder interval, and
  `lemma_mod_bound` (1403) requires positive modulus.
  `lemma_add_mod_noop` (1175) and
  `lemma_mul_mod_noop_general` (1439) concern modular
  arithmetic. Do not conflate mathematical division/modulo,
  signed truncation and Wasm overflow/trap behavior.
- `arithmetic/power.rs`: `pow` (43), `lemma_pow_adds`
  (138), `lemma_pow_distributes` (272).
  `arithmetic/power2.rs`: `pow2` (32), `is_pow2` (38)
  and its existential equivalence (57), unfolding (155),
  addition (167), subtraction (178) and strict monotonicity
  (191). These are potentially reusable for exact powers,
  binary limbs and finite dyadic scales.
- `arithmetic/mul.rs` lines 188/205 identify multiplicative
  upper bound and strict upper bound lemmas;
  `arithmetic/logarithm.rs` lines 38/124 define `log`
  and `lemma_log_pow`. Their individual premises still
  need to be discharged by the obligation.
- `arithmetic/overflow.rs` expands one macro into six
  `CheckedU*` types (302-307). The ghost natural value and
  optional machine value track overflow; `new` (119),
  `is_overflowed` (148), `unwrap` (159) and checked
  add/multiply methods (187-260) are distinct from ordinary
  Wasm wrapping and from measuring native arithmetic overhead.
  The source comments describe this upstream library as
  verified. This census did not run its verifier.

Adopt named reusable proof functions only if a concrete
independent obligation warrants them, not for inventory inflation.
Keep vstd trust assumptions visible and prove domain/width/bounds
before interpreting symbolic values. Keep source proof, actual
emitted artifact verification, and downstream proof reuse separate.
Record new exact proof and negative-control evidence only after an
authorized successful verifier result; preparation, upstream API
availability, existing solver modes and this census add **zero**
new proof credit.
