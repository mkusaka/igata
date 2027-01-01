# Pinned Verus attribute parser (F06)

Scope: the [official attribute parser](https://github.com/verus-lang/verus/blob/fb5279106582f89d3b3124a4650f55c31780443c/source/rust_verify/src/attributes.rs) at the verifier's exact revision; **88,296 bytes**, Git blob `33afa811e4289f0d3bcd3ae3af27a0620300e556`, SHA-256 `cc945842d99d3f253de3e7cb56eef3f6ca494edd327df7346d6ef2f3adcbfd3e`. This indexes distinct outer attribute names matched in the three explicit prefix branches (lines 515–1022). A parser branch is not a promise that every use is public, accepted, sound in every context, or exercised by Igata. Subarguments, rustc attributes, different spellings lowered by macros and downstream checks are separate.

### `verifier::` branch: 69 distinct spellings

| Interpretation | Matched names |
| --- | --- |
| Direct forms with linked Igata evidence | trigger, opaque |
| Explicit deprecation diagnostics | verify, broadcast_forall, prune_unless_this_module_is_used |
| Diagnostic marker that returns an error, not a usable feature | invalid_trigger_attribute |
| Legacy aliases or migration control, not three additional theorems | maybe_negative, strictly_positive, deprecated_postcondition_mut_ref_style |
| External-contract, assumption or primitive boundary; do not add to obtain a pass | external_body, external, external_fn_specification, external_type_specification, external_derive, external_trait_specification, external_trait_extension, assume_external_impl, external_trait_private_bound, assume_termination, assume_compatibility_with_trait_spec, assume, tracked_swap_primitive, tracked_take_option_primitive, assume_unsupported_attributes, create_open_invariant_credit |
| Recognized form; no direct use is asserted by this index | spec, proof, exec, proof_note, custom_err, auto_trigger, all_triggers, verus_macro, opaque_outside_module, inline, ext_equal, tracked_block, proof_in_spec, reject_recursive_types, reject_recursive_types_in_ground_variants, accept_recursive_types, broadcast_use_by_default_when_this_crate_is_imported, no_auto_trigger, when_used_as_spec, allow_in_spec, atomic, invariant_block, open_au_block, bit_vector, decreases_by, recommends_by, returns, integer_ring, nonlinear, spinoff_prover, loop_isolation, allow_complex_invariants, auto_ext_equal, memoize, rlimit, allow, truncate, sealed, internal_trait, prophetic, type_invariant, impls_cannot_extend_spec, exec_allows_no_decreases_clause, deny |

`prune_unless_this_module_is_used` has no effect in this parser. Two recursion aliases have “remove” TODOs, not an explicit current warning. The migration control has more than one argument form. Forms grouped as a trust boundary are not equivalent: an external declaration, a primitive marker and an assumed proposition require different justifications.

### Other prefixes

* Macro-internal (45): spec, proof, exec, infer_mode, infer_proph, trigger, auto_trigger, all_triggers, verus_macro, verify, proof_block, ghost_block_wrapped, tracked_block_wrapped, ghost_wrapper, ghost_determined_type, proof_with_follow, external_body, external_trait_blanket, open, closed, uninterp, returns, reveal_group, header_unwrap_parameter, reveal_fn, const_body, broadcast_use_reveal, broadcast_forall, for_loop, auto_decreases, auto_loop_ensures, prover, via, unwrapped_binding, size_of, item_broadcast_use, get_field_many_variants, size_of_broadcast_proof, external_fn_specification, open_visibility_qualifier, item_macro_call_begin, item_macro_call_end, structural_const_wrapper, loop_isolation_boundary, logatom_function_call. The provenance check at lines 221–250 rejects handwritten internal attribute paths; these are not recommended user annotations.
* `verus::` trust labels (2): trusted, untrusted. The trusted-spec argument is a distinct form, not another outer name. A trust label is not proof.
* Three branches therefore contain 116 name/prefix entries and 104 different spellings. Those are parser census counts, **not proof coverage**.

### Witnesses and limits

In Igata tree `711091708761e439e38751df75f29d56c89b68e69c53396ae03f7c4361f198f8`, the 330 tracked `.rs` files and 13 `.rs.in` templates below `verification/`, excluding Kani/Loom, yielded 1,150 literal trigger annotations across 155 files and 49 literal `verifier::opaque` annotations across 30 files. This was a line-level spelling census, not a macro expansion or solver run. It includes positive and negative inputs, and the counts are not coverage scores. See the [temporal rank proof and its receipt](../../verification/tla/wait_notify_rank_evidence.json) for a real trigger use and the [historical realloc slot record](../../verification/w03_realloc_slots_evidence.json) for real opaque helpers. Other surface syntax can exercise a technique without the literal attribute spelling; [the pinned LE helper](../../verification/w03_number_evidence.json) uses bit-vector reasoning. No new verifier command, trust assumption or ordinary dependency was introduced.
