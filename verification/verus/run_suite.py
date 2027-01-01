#!/usr/bin/env python3
"""Re-run independent Wasm specifications and actual artifact proof cuts.

Each case writes a distinct receipt. Expected false postconditions must
fail at their exact negative source locations; a timeout, unknown runner,
compile error or absent ordinary consumer is never accepted as success.
"""
from __future__ import annotations
import argparse
import ast
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
VERIFICATION = ROOT / 'verification'
sys.path.insert(0, str(VERIFICATION))
VERSION = '0.2026.12.27.fb52791'
MIN_SOURCE_OBLIGATIONS = 161
MIN_NEGATIVE_OBLIGATIONS = 61
MIN_PENDING_OBLIGATIONS = 17
MIN_PENDING_NEGATIVES = 7
# Artifact procedures deliberately register their normal consumer.
# A new verify_*.py runner must be registered, not silently skipped.
ARTIFACTS = {
    'verify_chain.py': ('chain', 'compiler', 'check_ordinary_chain.py', []),
    'verify_i32.py': ('i32', 'compiler', 'check_ordinary_i32.py', []),
    'verify_i64.py': ('i64', 'compiler', 'check_ordinary_i64.py', []),
    'verify_float_reinterpret.py': ('float-reinterpret', 'compiler', 'check_ordinary_float_reinterpret.py', []),
    'verify_division.py': ('integer-division', 'compiler', 'check_ordinary_division.py', []),
    'verify_compare_convert.py': ('compare-convert', 'compiler', 'check_ordinary_compare_convert.py', []),
    'verify_typed_scalar_demo.py': ('typed-scalar', 'compiler', 'check_ordinary_typed_scalar.py', []),
    'verify_typed_control_demo.py': ('typed-control', 'compiler', 'check_ordinary_typed_control.py', []),
    'verify_typed_float_demo.py': ('typed-float', 'compiler', 'check_ordinary_typed_float.py', []),
    'verify_control.py': ('control', 'compiler', 'check_ordinary_control.py', ['--case', 'branch']),
    'verify_countdown.py': ('countdown', 'compiler', 'check_ordinary_control.py', ['--case', 'countdown']),
    'verify_global.py': ('global', 'compiler', 'check_ordinary_control.py', ['--case', 'global']),
    'verify_optimizer_selector.py': ('selector', 'predicate', None, []),
    'verify_optimizer_comparison.py': ('comparison', 'predicate', None, []),
    'verify_optimizer_take.py': ('optimizer-take', 'predicate', None, []),
    'verify_optimizer_take_bridge.py': ('optimizer-take-bridge', 'predicate', None, []),
    'verify_optimizer_emit_push.py': ('optimizer-emit-push', 'predicate', None, []),
    'verify_optimizer_resolve.py': ('optimizer-resolve', 'predicate', None, []),
    'verify_optimizer_terminal.py': ('optimizer-terminal', 'predicate', None, []),
    'verify_optimizer_emit_threshold.py': ('optimizer-emit-threshold', 'predicate', None, []),
    'verify_memory_helpers.py': ('memory-helpers', 'compiler', 'check_ordinary_memory_helpers.py', []),
    'verify_memory.py': ('fused-memory', 'compiler', 'check_ordinary_memory.py', []),
    'verify_downstream_chain.py': ('downstream-chain', 'compiler', 'check_ordinary_downstream_chain.py', []),
}
# The arbitrary-input CLI requires an independently supplied Wasm artifact.
# Its complete proof/prepare/unsupported/mapping pipeline is exercised by the
# registered real-binary demo, including the ordinary consumer of that result.
# Keep this explicit mapping fail-closed against unregistered verify_*.py files.
ATTACHMENT_ENTRYPOINTS = {
    'verify_typed_scalar.py': 'verify_typed_scalar_demo.py',
    'verify_typed_control.py': 'verify_typed_control_demo.py',
    'verify_typed_store.py': 'verify_typed_store_demo.py',
    'verify_typed_float.py': 'verify_typed_float_demo.py',
    'verify_typed_bitcount.py': 'verify_typed_bitcount_demo.py',
    'verify_typed_division.py': 'verify_typed_division_demo.py',
}
DEPENDENT_ARTIFACTS = {'verify_countdown_failure.py', 'verify_countdown_failure_frame.py', 'verify_typed_store_demo.py', 'verify_i32_extra.py', 'verify_bitcounts.py', 'verify_typed_bitcount_demo.py', 'verify_typed_store_sidecar_demo.py', 'verify_typed_division_demo.py'}
SUMMARY = re.compile(r'verification results:: (\d+) verified, (\d+) errors')
ERROR = re.compile(r'(?m)^error: ([^\n]+)')
PROOF_FN = re.compile(r'\bproof fn\s+([A-Za-z_]\w*)\s*\(')
LOCATION = re.compile(r'(?m)^\s*--> (.+?):(\d+):(\d+)\s*$')

# Independently verified W03 mathematical cuts retain their exact original
# negative source bytes and named postconditions rather than being renamed to
# the historical `incorrect_` convention. Explicit names, source digests and
# observed primary spans are pinned; no generic non-prefix admission.
NAMED_NEGATIVE_SOURCES = {
    'w03_seed_frame_negative.rs': ('fd7684238830f68ba85a5f89252a04239e00fae520d811a3b3f8367aa2a661fc', (
        ('swapped_result_words', 13, 13),
        ('spuriously_grown_memory', 20, 13),
        ('clobbered_following_byte', 27, 13),
    )),
    'w03_string_frame_negative.rs': ('4e9cbfbd7248476695e2cbbd1c1d081cb5e36882de1cdc9713c1e73c1c79e622', (
        ('count_characters_instead_of_bytes', 12, 13),
        ('swap_descriptor_words', 20, 13),
        ('append_spurious_nul_to_empty_payload', 28, 13),
    )),
    'w03_child_memories_negative.rs': ('693fb53982250efedef16820ab474134c869f1d9260b9a3ce9849f2302de494d', (
        ('different_names_always_admit_private_write', 13, 13),
        ('aliased_observer_still_sees_old_byte', 17, 13),
        ('distinct_sibling_payload_is_overwritten', 21, 13),
    )),
    'w03_utf8_scalar_negative.rs': ('9b4f7178634256f8e7be3061ee784d473ffe1aa0b292e4bc8918a5d6ef066902', (
        ('lambda_fits_one_byte', 8, 13),
        ('accept_overlong_nul', 12, 13),
        ('encode_a_surrogate', 16, 13),
        ('accept_above_last_scalar', 20, 13),
    )),
    'w03_utf8_text_negative.rs': ('8748e68820e7cb34f770731a5dadccafe32bd49e0f72e3831c1d1f8c59220454', (
        ('an_invalid_interior_scalar_is_ignored', 8, 13),
        ('embedded_nul_terminates_the_text', 18, 13),
        ('empty_text_includes_a_nul_terminator', 32, 13),
    )),
    'w03_utf16_scalar_negative.rs': ('afef36ee6e0fb73e992de8e90ae1f471681b0db60de8df6790c999bbcf885c7a', (
        ('incorrect_supplementary_is_one_unit', 8, 13),
        ('incorrect_reverse_order_decodes', 12, 13),
        ('incorrect_lone_high_is_a_scalar', 16, 13),
        ('incorrect_post_surrogate_bmp_is_two_units', 20, 13),
    )),
    'w03_utf16le_stream_negative.rs': ('773affb2c0d7310e63358d9a3aba2f77cccdd364ffda17129a46d4f3bc7423e0', (
        ('incorrect_endian_swap_is_invisible', 8, 13),
        ('incorrect_trailing_odd_byte_is_ignored', 12, 13),
        ('incorrect_split_surrogate_is_complete', 20, 13),
        ('incorrect_empty_stream_has_terminator', 24, 13),
    )),
    'w03_string_lift_negative.rs': ('bbec6cc524038b05776d745ce8b9fa4c5d8b53bd0170061c8b77a9aafa1b9445', (
        ('incorrect_range_failure_refunds_charge', 7, 13),
        ('incorrect_short_budget_checks_range_first', 10, 13),
        ('incorrect_wide_size_overflow_reports_charge', 13, 13),
        ('incorrect_bad_utf16_refunds_charge', 16, 13),
    )),
    'w03_number_tree_negative.rs': ('51125773c130e87ab7dfd4cd2d371c8deee88b78d496c71b8c3f620c47f280ed', (
        ('incorrect_product_can_skip_alignment',7,13),
        ('incorrect_waste_full_alignment_unit',10,13),
        ('incorrect_sum_tag_width_for_257',13,13),
        ('incorrect_complete_descriptor_is_a_numeric_scalar',16,13),
        ('incorrect_tail_starts_at_zero',19,13),
        ('incorrect_selected_arm_starts_on_tag',22,13),
        ('incorrect_second_product_field_skips_padding',25,13),
    )),
    'wasm_contiguous_fill_wrap_negative.rs': ('44de857dbd125387b2feecb12adc14a27911dc29b1f7f0f38f6740a09f0fe933', (
        ('incorrect_wrap_traps_after_last_address',6,13),
        ('incorrect_wrap_omits_address_zero',9,13),
        ('incorrect_wrap_overwrites_neighbor',12,13),
        ('incorrect_zero_count_zero_iterations',15,13),
        ('incorrect_outside_start_succeeds',18,13),
    )),
    'wasm_contiguous_fill_negative.rs': ('5dc0c6a6400ad384bef2858eaf5615cdc5c7979189d26f43258d768e8bc186d4', (
        ('incorrect_zero_count_skips_first_store',6,13),
        ('incorrect_partial_effect_is_rolled_back',9,13),
        ('incorrect_high_byte_is_written',12,13),
        ('incorrect_neighbor_is_overwritten',15,13),
        ('incorrect_one_iteration_takes_backedge',18,13),
    )),
    'wasm_countdown_derived_negative.rs': ('f8ec8a8f7b8c9ae31ced5da8b5124be67dc7dce8e469f011645a9d5e86f84e56', (
        ('incorrect_invariant_ignores_increment',6,13),
        ('incorrect_rank_increases',9,13),
        ('incorrect_one_step_count',12,13),
        ('incorrect_exit_result',15,13),
    )),
    'wasm_meter_schedule_negative.rs': ('a1a5f60da068b9231bee85845d58d40e049968f69f0db92ddd50acf60060d8e3', (
        ('incorrect_discount_noop',6,13),
        ('incorrect_charge_all_up_front',10,13),
        ('incorrect_delay_interrupt',14,13),
        ('incorrect_mutate_global_before_cancel',18,13),
        ('incorrect_deadline_before_cancel',22,13),
    )),
    'wasm_store_windows_negative.rs': ('671c484669b7c42b57e9841a49e9d0b8860793d1c6a44880203052ebceef46ff', (
        ('incorrect_get_index',6,13),
        ('incorrect_set_to_nop',9,13),
        ('incorrect_tee_to_drop',12,13),
        ('incorrect_other_destination_overwrites',15,13),
        ('incorrect_side_entry_allowed',18,13),
        ('incorrect_intermediate_observation',22,13),
    )),
    'wasm_copy_sequence_negative.rs': ('8968ffdf1f67937c56bc6160ee04a0fa8573a2054611808ac652960a07bd1d9c', (
        ('incorrect_tee_value_disappears_at_end',10,13),
        ('incorrect_old_destination_survives',14,13),
        ('incorrect_unequal_first_copy_can_disappear',18,13),
        ('incorrect_clear_boundary_can_reuse_old_alias',22,13),
        ('incorrect_stale_metadata_after_real_copy',26,13),
        ('incorrect_shorter_target_keeps_certificate',29,13),
    )),
    'wasm_copy_versions_negative.rs': ('e04a1dde3a9a5a59ea44ba7a0120ac18b587e01682941fe96c63707682b3e7c3', (
        ('incorrect_stale_alias_still_redirects',8,13),
        ('incorrect_version_reuse_preserves_invariant',11,13),
        ('incorrect_barrier_keeps_prior_key',17,13),
        ('incorrect_invalid_source_is_well_formed',20,13),
        ('incorrect_plain_write_keeps_outgoing_key',23,13),
    )),
    'wasm_copy_elision_negative.rs': ('c2a037d5f8915eb62f043427f42a2d30a7ea6b70beb85310a82c62d4cdfa88f4', (
        ('incorrect_stale_values_can_elide_set',8,13),
        ('incorrect_stale_values_can_elide_tee',11,13),
        ('incorrect_tee_discards_top',14,13),
        ('incorrect_set_preserves_intermediate_stack',17,13),
        ('incorrect_missing_local_is_safe',20,13),
    )),
    'w03_number_callers_negative.rs': ('49404af5f82f9ada2e20f1b4bd64f6e9ad3648d896cf11a4dd8f8efa2aa834bd', (
        ('incorrect_unsized_tail_always_safe',7,13),
        ('incorrect_valid_word_makes_short_prefix_safe',10,13),
        ('incorrect_small_tag_has_four_byte_width',13,13),
        ('incorrect_scalar_layout_accepts_wide_copy',16,13),
    )),
    'w03_latin1_negative.rs': ('7b40120ddb723e581834db5c549a29a299ea4717ac6f9e81150b0f395bbc9d6c', (
        ('incorrect_high_byte_is_unchanged',7,13),
        ('incorrect_utf8_looking_input_becomes_one_scalar',10,13),
        ('incorrect_nul_terminates',13,13),
        ('incorrect_empty_inserts_a_terminator',16,13),
    )),
    'w03_utf16_ascii_negative.rs': ('b763df9237300513833f46afde2bb7f109a4baed18eb8b97b96fa564d7f7bf93', (
        ('incorrect_fourth_high_bit_is_clear', 7, 13),
        ('incorrect_nonascii_tail_ignored', 10, 13),
        ('incorrect_big_endian_ascii_accepted', 13, 13),
        ('incorrect_shortcut_rejection_is_bad_text', 16, 13),
    )),
    'w03_argument_list_negative.rs': ('0f5953e74dd50d86b7337fb40504a1a65be709384f63fbdabc1e9077d0d45292', (
        ('incorrect_outer_counts_utf8_bytes', 36, 13),
        ('incorrect_inner_counts_scalars', 42, 13),
        ('incorrect_overlap_is_admissible', 51, 13),
    )),
}
# Only this pinned source contains two true auxiliary witness proofs. Their
# actual 44 verified obligations include both helpers, versus 42 positive
# obligations in the independent model. Neither helper may be rejected.
NAMED_NEGATIVE_WITNESSES = {'w03_argument_list_negative.rs': {'planned_one_is_valid', 'checked_element'}, 'wasm_countdown_batch_fragment_negative.rs': {'concrete_counterexample_is_admitted'}}
NAMED_NEGATIVE_MINIMA = {'w03_argument_list_negative.rs': 44, 'wasm_countdown_batch_fragment_negative.rs':174}
# A separate historical executable body-mutation family, not a proof-fn
# false-contract family. Its exact negative overlay is admitted by digest.
HISTORICAL_EXECUTABLE_NEGATIVES = {
    'w03_realloc_slots_negative.rs': ('fc0f287d4e5ce0e5c7a58944af49a5199afd1218e3d4f23cbf1f07e239fbb703', (
        ('incorrect_alignment_operand',10,13),
        ('incorrect_mask_union',28,13),
        ('incorrect_next_slot',46,13),
    )),
    'w03_number_negative.rs': ('abb2c5fde40458d2a211895b14638eae06d43a11c84819da0d856fcf0eec02b8', (
        ('incorrect_nonzero_padding', 8, 17),
        ('incorrect_big_endian_result', 18, 17),
        ('incorrect_full_width_not_copied', 28, 17),
    )),
    'w03_span_negative.rs': ('76f8420b8e6f77dbd28deaadda066b1c578bdabef291311a83bb8b4201ed83d4', (
        ('incorrect_unaligned_accepted', 13, 13),
        ('incorrect_exact_end_rejected', 24, 13),
        ('incorrect_wrap_instead_of_trap', 35, 13),
    )),
    'w03_debit_negative.rs': ('f336ef3bcefbc028a04c0dfde4dc6dbc1e0e25f37c4c1c357e5d2d307371803a', (
        ('incorrect_free_debit', 12, 13),
        ('incorrect_error_kind', 19, 13),
        ('incorrect_error_writes_zero', 26, 13),
    )),
    'w03_discriminant_negative.rs': ('5c06bea270b55c237633516795db5c99e814928a0b87ff7e3399c287529562b1', (
        ('incorrect_shrink_at_256', 9, 13),
        ('incorrect_shrink_at_65536', 21, 13),
        ('incorrect_widest_tag', 33, 13),
    )),
}
# Separate exact proof-source consumer family: one precondition plus two
# postconditions. No wider admission for precondition failures.
HISTORICAL_CONTRACT_CLIENT_NEGATIVES = {
    'w03_realloc_contract_consumer_negative.rs': ('5ad4ad9f953527106271d5df2288457ed1f60e3d439a03590f90380b5424c754', (
        ('incorrect_short_access',7,5), ('incorrect_arithmetic',11,13),
        ('incorrect_unrelated_slot_overwritten',15,13),
    )),
}
# Exact historical countdown executable mutants: assertions, not false spec
# postconditions. Only these digest-pinned primary source spans are admitted.
HISTORICAL_BATCH_ASSERTION_NEGATIVES = {
    'wasm_countdown_batch_fragment_negative.rs': ('c3b4b48ba2ed7c4de429b139fb365a3f2a67ba4299d722e6e1a118e8246d78f3', (
        ('incorrect_short_batch',15,12),
        ('incorrect_remaining_slot',90,12),
        ('incorrect_prepaid_charge',112,12),
    )),
}
F32_BATCH_ASSERTIONS = {
    'incorrect_short_batch': 'assert(extra as nat==extra_of(ent,f0));',
    'incorrect_remaining_slot': 'assert(x@[0] as int==r as int-1);',
    'incorrect_prepaid_charge': 'assert(rt.limits.fuel as int==f0 as int-12*(extra as int));',
}
# Exact generic <S> families only. The fallback proof-fn grammar remains
# unchanged; declared names, generic parameter spelling and primary spans
# are admitted only for these digest-pinned source paths.
GENERIC_SOURCE_NEGATIVES = {
    'wasm_simd_mixed_memory_steps_negative.rs': ('702b8ef6cc8a453e2326b394e2974667a3c87d5c5084e7e19bf32aa34e71d3d8', (
        ('incorrect_mixed_mem_next_keeps_pc',11,13),
        ('incorrect_mixed_mem_next_changes_locals',15,13),
        ('incorrect_mixed_mem_next_changes_opaque_prefix',19,13),
        ('incorrect_mixed_mem_next_changes_float_prefix',23,13),
        ('incorrect_mixed_load_changes_store',27,13),
        ('incorrect_mixed_mem_oob_becomes_invalid',31,13),
        ('incorrect_mixed_oob_changes_store',35,13),
        ('incorrect_mixed_mem_missing_operands_accepted',39,13),
    )),
    'wasm_simd_mixed_relation_steps_negative.rs': ('fcbc75cf29201f3aaf0a24f4f0a30f459788ca65021803a92ec4383c51137e3c', (
        ('incorrect_mixed_relation_keeps_pc',12,13),
        ('incorrect_mixed_relation_changes_store',16,13),
        ('incorrect_mixed_relation_changes_scalar_prefix',20,13),
        ('incorrect_mixed_relation_invalid_is_rejected',24,13),
        ('incorrect_mixed_relation_outside_is_invalid',28,13),
        ('incorrect_mixed_relation_rejected_is_outside',32,13),
        ('incorrect_mixed_relation_distinct_collapses',36,13),
        ('incorrect_splat_arithmetic_advances_only_one',40,13),
        ('incorrect_splat_arithmetic_drops_result',44,13),
    )),
    'wasm_simd_float_scalar_steps_negative.rs': ('d04e3a59a0c125e02b535c978222993514a92202f692d449a8e9c0353ac95979', (
        ('incorrect_splat_canonicalizes_nan_payload',10,13),
        ('incorrect_replace_changes_selected_bits',14,13),
        ('incorrect_replace_changes_other_lane',18,13),
        ('incorrect_extract_produces_vector',22,13),
        ('incorrect_mixed_float_changes_store',26,13),
        ('incorrect_mixed_float_discards_prefix',30,13),
        ('incorrect_splat_wrong_float_format_accepted',34,13),
        ('incorrect_replace_integer_scalar_accepted',38,13),
        ('incorrect_extract_invalid_lane_accepted',42,13),
    )),
    'wasm_simd_float_width_steps_negative.rs': ('dcd8515751331cf33da6fcec40631519e023ce989c6af04b05766a903b33785f', (
        ('incorrect_width_projected_total_rejected',13,13),
        ('incorrect_width_projected_unique_changes_value',17,13),
        ('incorrect_width_projected_wrong_deterministic_not_rejected',21,13),
        ('incorrect_width_projected_distinct_collapses',25,13),
        ('incorrect_width_projected_invalid_rejected',29,13),
        ('incorrect_width_projected_changes_store',33,13),
    )),
    'wasm_simd_float_sqrt_steps_negative.rs': ('6390024d8e7ac22c7d10463bf8402b5207a8ce6ce0a8a5f19213a798b1da143d', (
        ('incorrect_sqrt_projected_total_rejected',13,13),
        ('incorrect_sqrt_projected_unique_changes_value',17,13),
        ('incorrect_sqrt_projected_wrong_deterministic_not_rejected',21,13),
        ('incorrect_sqrt_projected_distinct_collapses',25,13),
        ('incorrect_sqrt_projected_invalid_rejected',29,13),
        ('incorrect_sqrt_projected_changes_store',33,13),
    )),
    'wasm_simd_float_numeric_steps_negative.rs': ('afc34a623a8ddc3f9b5254b7a6a276d671225d9ec01648dc23d880963e70a677', (
        ('incorrect_numeric_vec_step_keeps_pc',9,13),
        ('incorrect_numeric_vec_step_changes_store',13,13),
        ('incorrect_numeric_vec_step_changes_locals',17,13),
        ('incorrect_numeric_vec_step_discards_prefix',21,13),
        ('incorrect_numeric_vec_outside_is_invalid',25,13),
        ('incorrect_numeric_vec_outside_is_rejected',29,13),
        ('incorrect_numeric_vec_rejected_is_invalid',33,13),
        ('incorrect_numeric_vec_invalid_is_outside',37,13),
        ('incorrect_numeric_vec_erases_distinct_choices',41,13),
    )),
    'wasm_simd_unary_relation_projection_negative.rs': ('aac341093156bf9f73b361f68edeb35cc79ca580ecb2b6e43b6cc08b38a9c618', (
        ('incorrect_unary_relation_keeps_pc',8,13),
        ('incorrect_unary_relation_changes_store',12,13),
        ('incorrect_unary_relation_changes_locals',16,13),
        ('incorrect_unary_relation_discards_prefix',20,13),
        ('incorrect_unary_relation_outside_is_invalid',24,13),
        ('incorrect_unary_relation_rejected_is_outside',28,13),
        ('incorrect_unary_relation_invalid_is_rejected',32,13),
        ('incorrect_unary_relation_erases_choices',36,13),
    )),
}
# Exact historical full-frame proof client, executable pub fn with false
# postconditions; not an admitted generic assertion failure.
HISTORICAL_PUBLIC_CLIENT_NEGATIVES = {
    'wasm_countdown_dispatch_frame_negative.rs': ('8c48effdf040344bcb8a93adc3257c8d49b01acfe931019ea14851e1b8825ef1', (
        ('incorrect_early_fuel',6,13),
        ('incorrect_early_high_half',10,13),
        ('incorrect_exit_slot',14,13),
    )),
}
EXECUTABLE_NEGATIVE_FN = re.compile(r'(?m)^fn\s+([A-Za-z_]\w*)\s*\(')


# Separate abstract spool-math family retains original source module names.
SPOOL_NEGATIVE_PATH = VERIFICATION / 'spool-math' / 'negative.rs'
SPOOL_NEGATIVE_RECORD = ('669e7070fd0b76dfe6434242721a1bbc3916191ec16010eba260600d5acfb16d', (
    ('wrong_arrival_order', 6, 13),
    ('wrong_duplicate_ordinal', 12, 13),
    ('wrong_missing_ordinal', 18, 13),
    ('wrong_truncated_descriptor', 24, 13),
    ('wrong_offset_payload', 31, 13),
))


ABSTRACT_NEGATIVE_RECORDS = {SPOOL_NEGATIVE_PATH.resolve(): SPOOL_NEGATIVE_RECORD,
    (VERIFICATION/'wasm_br_table_range_partition_negative.rs').resolve(): ('36ac840b8cf98b122ceaa13e744d839f6f5b2169d382a8b7220e7d5dbc283117', (
        ('incorrect_omit_inclusive_upper',6,13),
        ('incorrect_cross_default_gap',9,13),
        ('incorrect_out_of_bounds_reuses_last_arm',12,13),
        ('incorrect_unsigned_high_bit_wraps_into_first_arm',15,13),
    )),
    (VERIFICATION/'generic_source_first_failure_negative.rs').resolve(): ('9fd9976c2451fcd57d63c4268945f4d4760e956f6991923ad05c59961668ed74', (
        ('incorrect_generic_failure_index_is_local',8,13),
        ('incorrect_generic_failure_rolls_back_state',11,13),
        ('incorrect_generic_failure_changes_reason',14,13),
        ('incorrect_generic_failed_left_runs_suffix',17,13),
        ('incorrect_generic_completed_prefix_wrong_state',20,13),
    )),
    (VERIFICATION/'arena-epoch-math'/'negative.rs').resolve(): ('8ca686304657ebc8797290cdb537b506eed5c10c0b078ee48d4ad271d0307189', (
        ('wrong_reset_with_lease',6,13),
        ('wrong_stale_epoch',9,13),
        ('wrong_consumed_root',12,13),
        ('wrong_published_lease_reset',15,13),
        ('wrong_pending_reset',18,13),
        ('wrong_append_changes_render',21,13),
    )),
    (VERIFICATION/'spool-descriptor-math'/'negative.rs').resolve(): ('793eea0c5c7d8fa7bea264bb11e2dc3df88c8050b602d4cc2ed3b4aee40dde07', (
        ('wrong_none_collapses_empty',6,13),
        ('wrong_drop_empty_group',9,13),
        ('wrong_field_length_same_total',12,13),
        ('wrong_truncated_file',15,13),
        ('wrong_overlapping_offset',18,13),
        ('wrong_gapped_offset',21,13),
        ('wrong_duplicate_ordinal',24,13),
        ('wrong_reordered_ordinal',27,13),
        ('wrong_spool_masks_lower',30,13),
    )),
    (VERIFICATION/'bounded-completion-math'/'negative.rs').resolve(): ('f60c05d87edf94421ed408ac2c3d3e7a5bf25ab5101a7c9f5fac4e131e8e4a4e', (
        ('wrong_premature_empty',8,13),
        ('wrong_omit_duplicate_pops',11,13),
        ('wrong_smaller_bound',14,13),
        ('wrong_revive_after_empty',17,13),
        ('wrong_forward_edge',20,13),
    )),
    (VERIFICATION/'worklist-dag-math'/'negative.rs').resolve(): ('32b9503bcdb5f4de580fc10c1157ce3522bd6c65a4404745f7f829403915dd8a', (
        ('wrong_drop_dependency',8,13),
        ('wrong_drop_root',11,13),
        ('wrong_incomplete_finish',14,13),
        ('wrong_extraneous_node',17,13),
        ('wrong_duplicate_fresh',20,13),
    )),
    (VERIFICATION/'wasm_simd_resolved_extended_load_negative.rs').resolve(): ('3dd82d6f64cd30797906c8b7e2bab1c0d638712061d16da54360bc959fade2f6', (
        ('incorrect_ext_uses_full_16byte_bound',12,13),
        ('incorrect_ext_signed_zero_extended',15,13),
        ('incorrect_ext_uses_decoy_memory',18,13),
        ('incorrect_ext_pc_not_advanced',21,13),
        ('incorrect_ext_ref_identity_lost',24,13),
        ('incorrect_ext_float_prefix_changed',27,13),
        ('incorrect_ext_mutates_full_store',30,13),
        ('incorrect_ext_oob_succeeds',33,13),
        ('incorrect_ext_oob_changes_store',36,13),
        ('incorrect_ext_invalid_width_not_invalid',39,13),
    )),
    (VERIFICATION/'wasm_simd_resolved_ref_memory_concat_negative.rs').resolve(): ('fcbd13aa1aae90ce7d7c63cae8a9f2bc3587a27c512fb50bbba1455965fb13b8', (
        ('incorrect_right_failure_index_is_local',9,13),
        ('incorrect_right_failure_index_ignores_left_length',12,13),
        ('incorrect_right_failure_rolls_back_left_write',15,13),
        ('incorrect_failed_left_executes_suffix',18,13),
        ('incorrect_failed_left_moves_failure_index',21,13),
        ('incorrect_rebase_mutates_before_state',24,13),
        ('incorrect_right_failure_prefix_is_not_completed',28,13),
    )),
    (VERIFICATION/'wasm_simd_resolved_ref_memory_chain_negative.rs').resolve(): ('292313e54a58c2978dbb16d7e9e85b0737b0373872ae44da49993b73493ae17d', (
        ('incorrect_chain_success_wrong_pc',11,13),
        ('incorrect_chain_success_changes_heap',15,13),
        ('incorrect_chain_success_changes_locals',19,13),
        ('incorrect_chain_refonly_changes_store',23,13),
        ('incorrect_chain_protected_identity_changes',27,13),
        ('incorrect_chain_failure_prefix_not_completed',31,13),
        ('incorrect_concrete_failed_cast_rolls_back_store',34,13),
        ('incorrect_concrete_failure_index_not_one',37,13),
        ('incorrect_concrete_failure_loses_reference_identity',40,13),
    )),
    (VERIFICATION/'closure-math'/'negative.rs').resolve(): ('1136eb586861e1d04e74bb3b4c2bb27a0bb0f702dd7aa26b6a1d8a4d90378438', (
        ('wrong_forward_single_pass',7,13),
        ('wrong_missing_rhs',10,13),
        ('wrong_missing_root',13,13),
        ('wrong_unrelated_version',16,13),
        ('wrong_forward_edge',21,13),
    )),
    (VERIFICATION/'live-dag-math'/'negative.rs').resolve(): ('93e5b335fa7cd9e7ee2f71075f2dd347f927a4f2ee504f2b8f7be697674dc62c', (
        ('wrong_missing_dependency',6,13),
        ('wrong_missing_root',9,13),
        ('wrong_late_version',12,13),
        ('wrong_width',15,13),
        ('wrong_missing_scratch',18,13),
    )),
    (VERIFICATION/'wasm_simd_mixed_typed_ref_steps_negative.rs').resolve(): ('c3c00f3a05b577230b49afdf1d558796bad5ab4aef909cbf650c45debe839373', (
        ('incorrect_typed_memory_breaks_reference_wf',13,13),
        ('incorrect_typed_memory_changes_reference_identity',17,13),
        ('incorrect_typed_oob_changes_heap',21,13),
        ('incorrect_ref_test_result_flips',25,13),
        ('incorrect_ref_test_changes_memory',29,13),
        ('incorrect_ref_cast_replaces_identity',33,13),
        ('incorrect_ref_cast_failure_is_invalid',37,13),
        ('incorrect_ref_cast_failure_changes_heap_or_store',41,13),
        ('incorrect_declared_ref_mismatch_allowed',45,13),
    )),
    (VERIFICATION/'ssa-schedule-math'/'negative.rs').resolve(): ('3c51a86b7f954bed149edcd6f660c25dea130bc14e44ac3afe22e858dc236438', (
        ('wrong_omitted_touched_slot',6,13),
        ('wrong_included_untouched_slot',11,13),
        ('wrong_duplicate_constructed',16,13),
        ('wrong_descending_order',21,13),
        ('wrong_out_of_range_included',26,13),
    )),
    (VERIFICATION/'ssa-writeback-math'/'negative.rs').resolve(): ('729549b16c67932eee68e02446507c0577f723a680afb8872120f25f04ad152a', (
        ('wrong_missing_final_scratch',6,13),
        ('wrong_late_recompute_from_written_slot',11,13),
        ('wrong_intermediate_observation_is_final',16,13),
        ('wrong_duplicate_writeback_schedule',21,13),
        ('wrong_untouched_slot_allowed',27,13),
        ('wrong_out_of_range_allowed',33,13),
    )),
    (VERIFICATION/'versioned-frame-math'/'negative.rs').resolve(): ('7dbb916e5dd636056961913473754ad576199c722ba8e6255c628f69b216a448', (
        ('wrong_late_alias_read',6,13),
        ('wrong_missing_scratch',11,13),
        ('wrong_new_version_not_visible',16,13),
        ('wrong_upper_bits_preserved',21,13),
        ('wrong_old_immutable_version_overwritten',26,13),
        ('wrong_external_pc_changed',31,13),
    )),
    (VERIFICATION/'staged-collector-math'/'negative.rs').resolve(): ('f8cc4a8b30f0bcd881a1b2ed00879d079800b03ea77a0b9c7379567f90eacbbd', (
        ('wrong_duplicate_accepted',9,13),
        ('wrong_missing_commits',13,13),
        ('wrong_later_error_priority',18,13),
        ('wrong_failure_commits_staged',23,13),
        ('wrong_late_after_seal',28,13),
        ('wrong_arrival_order_output',33,13),
    )),
    (VERIFICATION/'flush-threshold-math'/'negative.rs').resolve(): ('a8bd661f651b1927bc3fde0a33b1a98549c0a39e8d7c98ce44e2f5cf6af9cc95', (
        ('wrong_equal_threshold_flushes',10,13),
        ('wrong_oversized_buffer_part_disallowed',15,13),
        ('wrong_boundary_keeps_pending',20,13),
        ('wrong_hot_first',24,13),
        ('wrong_empty_boundary_part',28,13),
    )),
    (VERIFICATION/'emit-events-math'/'negative.rs').resolve(): ('5645867908b9d82c5c1313ac6a704b185c83053d418616a73f281c483cb26c75', (
        ('wrong_direct_never_overtakes_pending',10,13),
        ('wrong_hot_flush_before_cold',15,13),
        ('wrong_duplicate_token_removed',20,13),
        ('wrong_empty_file_emitted',25,13),
        ('wrong_final_boundary_leaves_pending',29,13),
    )),
    (VERIFICATION/'sort-order-math'/'negative.rs').resolve(): ('fbb7ddabd2ec1270c77d42960c86e50e2625661158a229eda2b64b6565c1d9a3', (
        ('wrong_weight_direction',6,13),
        ('wrong_equal_weight_ordinal_tie',12,13),
        ('wrong_duplicate_ordinal',18,13),
        ('wrong_missing_member',24,13),
        ('wrong_invalid_weight',36,13),
    )),
    (VERIFICATION/'load-bound-math'/'negative.rs').resolve(): ('8788fc1ce4eba41058431e3001bcd34633f47d2c4279799c930f3740ee9ce2ec', (
        ('wrong_total_sum_omits_weight',6,13),
        ('wrong_individual_bound_is_global',11,13),
        ('wrong_count_bound_without_weight',16,13),
        ('wrong_rounding_no_total_cap',21,13),
        ('wrong_hot_subset_bound_removed',25,13),
    )),
    (VERIFICATION/'hot-cold-math'/'negative.rs').resolve(): ('a8e486cbf4ea1784801f8290bd67cd8bd65667af90266617427a23e0de6b056e', (
        ('wrong_no_upper_clamp',6,13),
        ('wrong_no_cold_feasibility',10,13),
        ('wrong_half_tie_truncated',14,13),
        ('wrong_duplicate_ordinal_removed',18,13),
        ('wrong_zero_weight_total_positive',23,13),
    )),
    (VERIFICATION/'minload-math'/'negative.rs').resolve(): ('e382bd739c6d47e67136f82ca5fa81e108e7ef69169ebef547c709cfe50316ca', (
        ('wrong_stable_tie',6,13),
        ('wrong_nonminimum',11,13),
        ('wrong_spread_without_weight_bound',16,13),
        ('wrong_zero_weights_fill_all_groups',24,13),
    )),
    (VERIFICATION/'greedy-batch-math'/'negative.rs').resolve(): ('2b58b23bed116b75935e98d7c123cfb35539d0fc90818af06c46a4fa9f74beaa', (
        ('wrong_drop_initial_oversize',6,13),
        ('wrong_admit_later_overbudget',11,13),
        ('wrong_body_count_cap',16,13),
        ('wrong_skip_ordinal',21,13),
    )),
    (VERIFICATION/'parent-bucket-math'/'negative.rs').resolve(): ('a993d208871681aa2f58a6288084cf1d2f7fa7ab404f4d9a8c53c50328577b66', (
        ('wrong_function_order',7,13),
        ('wrong_duplicate_suppression',12,13),
        ('wrong_repeated_drain_observer',17,13),
        ('wrong_empty_observer',22,13),
    )),
    (VERIFICATION/'parent-chain-math'/'negative.rs').resolve(): ('3bed181e041d2595aa02facc99a63336744a9bb35b8db40c6bc00bffa2b63eeb', (
        ('wrong_reverse_parent_order',6,13),
        ('wrong_canonical_dedup',11,13),
        ('wrong_budget_truncated_as_complete',16,13),
        ('wrong_self_cycle_admitted',21,13),
    )),
    (VERIFICATION/'output-rollback-math'/'negative.rs').resolve(): ('d0243a55e597146796195257378cfb99ef7b97313205dc296db49e47a2b6ee20', (
        ('wrong_skip_newfile_removal', 6, 13),
        ('wrong_backup_contents', 11, 13),
        ('wrong_missing_restore', 16, 13),
        ('wrong_incomplete_success', 22, 13),
    )),
    (VERIFICATION/'earliest-error-math'/'negative.rs').resolve(): ('ca2edef3c8106e9aaf8ff921ad7869011bb18086e50b26ef6b2bb6a5fba76ac7', (
        ('wrong_arrival_first', 6, 13),
        ('wrong_highest_ordinal', 11, 13),
        ('wrong_missing_earlier', 17, 13),
        ('wrong_diagnostic_token', 23, 13),
    )),
    (VERIFICATION/'spool-range'/'negative.rs').resolve(): ('9144c14e125a60ac45a419d0b551ecb9178226c3b7eacb502468cf57a7b47b04', (
        ('wrong_wrapping_end', 6, 13),
        ('wrong_only_offset_checked', 10, 13),
        ('wrong_truncated_prefix', 14, 13),
        ('wrong_mutated_same_length', 18, 13),
        ('wrong_worker_index_remap', 22, 13),
        ('wrong_noncontiguous_concat', 37, 13),
    )),
    (VERIFICATION/'reachability-math'/'negative.rs').resolve(): ('94053208eb36eba97dbd73e64134868aa0ea28f659842b2caa7778da4c29e81a', (
        ('wrong_reverse_bucket_order', 6, 13),
        ('wrong_dedup_body_ids', 11, 13),
        ('wrong_repeated_drain', 16, 13),
        ('wrong_fifo_pop', 20, 13),
        ('wrong_missing_duplicate_event', 25, 13),
        ('wrong_empty_observer', 30, 13),
    )),
    (VERIFICATION/'stable-filter-math'/'negative.rs').resolve(): ('a421af433c99fdf4c5c78fd16848e8b03354e282f144461ee228bbcf7ac2de1d', (
        ('wrong_dedup', 6, 13),
        ('wrong_sort', 11, 13),
        ('wrong_reverse_scan', 16, 13),
        ('wrong_signature_leak', 21, 13),
        ('wrong_prefix_skip_matching_event', 26, 13),
        ('wrong_signature_index', 31, 13),
    )),
}

HOSTED_PURE_MATH_EXACT = {
    (VERIFICATION/'wasm_br_table_range_partition.rs').resolve(): ('01c4eb2297c8bdd5b2be1a23aa1c4aca9cf5995e0fd08a6e4fece0097a97e00d', 7, False, 0),
    (VERIFICATION/'wasm_br_table_range_partition_negative.rs').resolve(): ('36ac840b8cf98b122ceaa13e744d839f6f5b2169d382a8b7220e7d5dbc283117', 7, True, 4),
    (VERIFICATION/'generic_source_first_failure.rs').resolve(): ('571b66a78483091bd04550a74ab45475e520eeffea58b47ffc434276dca7aed1', 6, False, 0),
    (VERIFICATION/'generic_source_first_failure_negative.rs').resolve(): ('9fd9976c2451fcd57d63c4268945f4d4760e956f6991923ad05c59961668ed74', 6, True, 5),
    (VERIFICATION/'arena-epoch-math'/'positive.rs').resolve(): ('137e2b12e9130d101908b9f1ab50de397865ce57f1632ace5480ddd57aacd93c', 10, False, 0),
    (VERIFICATION/'arena-epoch-math'/'negative.rs').resolve(): ('8ca686304657ebc8797290cdb537b506eed5c10c0b078ee48d4ad271d0307189', 10, True, 6),
    (VERIFICATION/'spool-descriptor-math'/'positive.rs').resolve(): ('4756af79b963d1f3f14d757cc45a29296b4c17bfedfd876876a5c06339409ab3', 13, False, 0),
    (VERIFICATION/'spool-descriptor-math'/'negative.rs').resolve(): ('793eea0c5c7d8fa7bea264bb11e2dc3df88c8050b602d4cc2ed3b4aee40dde07', 13, True, 9),
}


def named_negative_record(target: Path):
    if target.resolve() in ABSTRACT_NEGATIVE_RECORDS:
        return ABSTRACT_NEGATIVE_RECORDS[target.resolve()]
    return NAMED_NEGATIVE_SOURCES.get(target.name) or HISTORICAL_EXECUTABLE_NEGATIVES.get(target.name) or HISTORICAL_CONTRACT_CLIENT_NEGATIVES.get(target.name) or HISTORICAL_BATCH_ASSERTION_NEGATIVES.get(target.name) or GENERIC_SOURCE_NEGATIVES.get(target.name) or HISTORICAL_PUBLIC_CLIENT_NEGATIVES.get(target.name)


def negative_source_functions(target: Path, source: str):
    if target.name == 'w03_number_negative.rs':
        # This one historical nested executable fragment has four-space indentation.
        # The registered digest and exact target path/span remain mandatory.
        return [(source.count('\n', 0, m.start()) + 1, m.group(1))
                for m in re.finditer(r'(?m)^    fn\s+([A-Za-z_]\w*)\s*\(', source)]
    if target.name in HISTORICAL_PUBLIC_CLIENT_NEGATIVES:
        return [(source.count('\n', 0, m.start()) + 1, m.group(1))
                for m in re.finditer(r'(?m)^pub fn\s+([A-Za-z_]\w*)\s*\(', source)]
    if target.name == 'wasm_simd_float_scalar_steps_negative.rs':
        # Only this exact digest-pinned family mixes three plain and six <S>
        # declarations. The general fallback and other generic families remain unchanged.
        return [(source.count('\n', 0, m.start()) + 1, m.group(1))
                for m in re.finditer(r'(?m)^proof fn\s+([A-Za-z_]\w*)(?:<S>)?\s*\(', source)]
    if target.name == 'wasm_simd_mixed_memory_steps_negative.rs':
        # This pinned family has precisely one opaque type parameter <O>.
        # Other <S> families and the fallback grammar remain unchanged.
        return [(source.count('\n', 0, m.start()) + 1, m.group(1))
                for m in re.finditer(r'(?m)^proof fn\s+([A-Za-z_]\w*)<O>\s*\(', source)]
    if target.name in GENERIC_SOURCE_NEGATIVES:
        return [(source.count('\n', 0, m.start()) + 1, m.group(1))
                for m in re.finditer(r'(?m)^proof fn\s+([A-Za-z_]\w*)<S>\s*\(', source)]
    if target.name in HISTORICAL_BATCH_ASSERTION_NEGATIVES:
        return [(source.count('\n', 0, m.start()) + 1, m.group(1))
                for m in re.finditer(r'(?m)^pub (?:proof )?fn\s+([A-Za-z_]\w*)\s*\(', source)]
    if target.name in HISTORICAL_EXECUTABLE_NEGATIVES or target.name in HISTORICAL_CONTRACT_CLIENT_NEGATIVES:
        return [(source.count('\n', 0, m.start()) + 1, m.group(1))
                for m in EXECUTABLE_NEGATIVE_FN.finditer(source)]
    return source_functions(source)


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def write_json(path: Path, obj: object) -> None:
    path.write_text(json.dumps(obj, indent=2) + '\n')


def emit_aggregate_summary(receipt: dict, suite: str, receipt_file: Path,
                           source_cuts=()) -> None:
    # Diagnostic projection of final on-disk receipt only. It cannot change
    # the original acceptance boolean, solver results, receipt or exit code.
    try:
        from suite_summary import emit_file
        source_ids = tuple((path.parent.name+'-'+path.name if path.parent != VERIFICATION else path.name, is_negative)
                           for path, is_negative, _ in source_cuts)
        emit_file(receipt, suite, receipt_file, source_ids)
    except Exception:
        try:
            print('IGATA_VERUS_AGGREGATE_SUMMARY '+json.dumps(
                {'summary_status':'unavailable','suite':suite if suite in ('proof','ordinary') else 'unknown'}),
                flush=True)
        except Exception:
            pass


def source_functions(source: str) -> list[tuple[int, str]]:
    return [(source.count('\n', 0, m.start()) + 1, m.group(1)) for m in PROOF_FN.finditer(source)]


def expected_negative_functions(target: Path, source: str) -> set[str]:
    functions = negative_source_functions(target, source)
    pinned = named_negative_record(target)
    if pinned is None:
        return {name for _, name in functions if name.startswith('incorrect_')}
    digest, spans = pinned
    expected = {name for name, _, _ in spans}
    witnesses = NAMED_NEGATIVE_WITNESSES.get(target.name, set())
    admitted = expected | witnesses
    actual = [name for _, name in functions]
    admitted_path = target.resolve() if target.resolve() in ABSTRACT_NEGATIVE_RECORDS else VERIFICATION / target.name
    if (target.resolve() != admitted_path.resolve()
            or sha(source.encode()) != digest or len(actual) != len(admitted)
            or set(actual) != admitted or len(spans) != len(expected) or expected & witnesses):
        raise ValueError('exact named negative source identity or obligation mismatch: ' + target.name)
    return expected


def checked_summary(code: int, log: str, target: Path, source: str,
                    negative: bool = False, minimum: int = MIN_SOURCE_OBLIGATIONS) -> dict:
    matches = SUMMARY.findall(log)
    if len(matches) != 1:
        raise ValueError('expected exactly one Verus result')
    verified, errors = map(int, matches[0])
    # This exact historical slot-slice family has a deliberately distinct
    # unrestricted positive and a concrete positive witness for its mutants.
    # The prior cast-advice/rlimit runs were not accepted. Never count them here.
    realloc_minima={'w03_realloc_slots.rs':182,'w03_realloc_slots_witness.rs':187,'w03_realloc_slots_negative.rs':187}
    realloc_minima.update({'w03_realloc_contract.rs':184,'w03_realloc_contract_consumer.rs':186,'w03_realloc_contract_consumer_negative.rs':186})
    realloc_minima.update({'wasm_countdown_batch_fragment.rs':170,'wasm_countdown_batch_fragment_negative.rs':174})
    realloc_minima.update({'wasm_countdown_dispatch_frame.rs':175,'wasm_countdown_dispatch_frame_negative.rs':175})
    if target.name in realloc_minima:
        if verified!=realloc_minima[target.name] or re.search(r'(?mi)^\s*(warning:|note: recommendation not met:)|rlimit',log):
            raise ValueError('historical executable slice has unexpected count or advice/limit diagnostic')
    if target.name in ('wasm_simd_resolved_extended_load.rs','wasm_simd_resolved_extended_load_negative.rs'):
        # Exact source family and counts; only unchanged inherited note locations.
        rec_path=VERIFICATION/'wasm_simd_resolved_extended_load_evidence.json'
        rec_bytes=rec_path.read_bytes()
        if sha(rec_bytes)!='570b5430d56f9e8d8fbe0bab1705a6857fb144e425e51e83b8974a37030d95f5':
            raise ValueError('resolved extended-load source receipt changed')
        ext=json.loads(rec_bytes)
        expected_sha=(ext['negative']['wasm_simd_resolved_extended_load_negative'] if negative else ext['positive'])['sha256']
        if sha(source.encode())!=expected_sha or verified!=427 or re.search(r'(?mi)^\s*(warning:|note: recommendation not met:)|rlimit',log):
            raise ValueError('resolved extended-load exact source/count/diagnostic mismatch')
        if any(sha((ROOT/p).read_bytes())!=info['sha256'] for p,info in {**ext['base_sources'],**ext['base_historical_receipts']}.items()):
            raise ValueError('resolved extended-load exact imported source/receipt mismatch')
        seen_notes=set()
        for block in re.split(r'(?m)(?=^(?:note:|error:|warning:|verification results::))',log):
            if not block.startswith('note:'):continue
            loc=LOCATION.search(block)
            if not loc:raise ValueError('resolved extended-load note without exact inherited location')
            p,ln,col=loc.groups();p=Path(p)
            if p.name!='wasm_semantics.rs' or (p.parent!=Path('.') and ((p if p.is_absolute() else ROOT/p).resolve()!=(VERIFICATION/'wasm_semantics.rs').resolve())):
                raise ValueError('resolved extended-load note outside admitted dependency')
            first=block.splitlines()[0]
            if re.fullmatch(r'note: function body check (?:has been running for|finished in) \d+ seconds?',first):
                kind=first.split(' for ')[0].split(' in ')[0];loc_ok=(int(ln),int(col))==(1391,7)
            else:
                kind=first
                loc_ok=(kind=='note: automatically chose triggers for this expression:' and (int(ln),int(col)) in ((2688,5),(2778,5))) or (kind=='note:   trigger 1 of 1:' and (int(ln),int(col)) in ((2689,17),(2779,17))) or (kind=='note: Verus printed one or more automatically chosen quantifier triggers' and (int(ln),int(col))==(2778,5))
            key=(kind,ln,col)
            if not loc_ok or key in seen_notes:raise ValueError('resolved extended-load unexpected inherited diagnostic')
            seen_notes.add(key)
        if negative and (log.count('error: aborting due to')!=1 or not log.rstrip().endswith('verification results:: 427 verified, 10 errors\nerror: aborting due to 10 previous errors')):
            raise ValueError('resolved extended-load ordinary terminal footer mismatch')
    if target.resolve() in HOSTED_PURE_MATH_EXACT:
        expected_sha,exact_count,expected_negative,expected_errors=HOSTED_PURE_MATH_EXACT[target.resolve()]
        if sha(source.encode())!=expected_sha or verified!=exact_count or negative!=expected_negative or errors!=expected_errors or re.search(r'(?mi)^\s*(warning:|note:)|rlimit',log):
            raise ValueError('hosted pure math exact source/count/diagnostic mismatch')
        terminal=f'verification results:: {exact_count} verified, {expected_errors} errors'
        if negative:terminal+=f'\nerror: aborting due to {expected_errors} previous errors'
        if not log.rstrip().endswith(terminal) or (negative and log.count('error: aborting due to')!=1):
            raise ValueError('hosted pure math terminal footer mismatch')
    diagnostics = list(ERROR.finditer(log))
    if not negative:
        if code != 0 or errors or diagnostics or verified < minimum:
            raise ValueError('independent source proof too small or failed')
        return {'verified': verified, 'errors': errors, 'exit': code}
    functions = negative_source_functions(target, source)
    expected = expected_negative_functions(target, source)
    named_spans = {name: (line, col) for name, line, col in (named_negative_record(target) or ('', ()))[1]}
    negative_minimum = max(minimum, NAMED_NEGATIVE_MINIMA.get(target.name, minimum))
    if not expected or code != 1 or errors != len(expected) or verified < negative_minimum:
        raise ValueError('expected exact negative proof count and source obligations')
    failed = []
    for i, error in enumerate(diagnostics):
        category = error.group(1)
        if category.startswith('aborting due to '):
            continue
        mixed_client = target.name in HISTORICAL_CONTRACT_CLIENT_NEGATIVES
        batch_assertion = target.name in HISTORICAL_BATCH_ASSERTION_NEGATIVES
        if category != 'postcondition not satisfied' and not (mixed_client and category == 'precondition not satisfied') and not (batch_assertion and category == 'assertion failed'):
            raise ValueError('negative produced an unrelated diagnostic: ' + category)
        block = log[error.end():diagnostics[i+1].start() if i+1 < len(diagnostics) else len(log)]
        loc = LOCATION.search(block)
        if not loc:
            raise ValueError('negative lacks a primary source location')
        path, line, column = loc.groups()
        location = Path(path)
        # rustc-style diagnostics can print an absolute path or a path
        # relative to this checkout. Never accept a mismatched file name.
        if not location.is_absolute():
            location = ROOT / location
        if location.resolve() != target.resolve():
            raise ValueError('negative failed outside its admitted source file')
        line = int(line)
        containing = [name for start, name in functions if start <= line]
        if not containing or containing[-1] not in expected:
            raise ValueError('negative did not fail its intended obligation')
        if batch_assertion:
            obligation=F32_BATCH_ASSERTIONS[containing[-1]]
            if category!='assertion failed' or source.splitlines()[line-1].strip()!=obligation or obligation not in block or 'assertion failed' not in block:
                raise ValueError('historical countdown mutant failed outside its exact executable assertion')
        elif mixed_client and containing[-1] == 'incorrect_short_access':
            if category != 'precondition not satisfied' or 'failed precondition' not in block:
                raise ValueError('historical realloc client did not reject short access')
            origin = re.search(r'(?m)^\s*::: (.+?):10:14\s*$', block)
            if not origin:
                raise ValueError('historical realloc client missing exact producer precondition')
            producer = Path(origin.group(1))
            if not producer.is_absolute():
                producer = ROOT / producer
            if producer.resolve() != (VERIFICATION/'w03_realloc_contract.rs').resolve():
                raise ValueError('historical realloc client failed a different producer precondition')
        elif category != 'postcondition not satisfied' or 'failed this postcondition' not in block:
            raise ValueError('negative did not fail its intended postcondition')
        if named_spans and named_spans[containing[-1]] != (line, int(column)):
            raise ValueError('named negative failed outside its exact primary source span')
        failed.append(containing[-1])
    if set(failed) != expected or len(failed) != len(expected):
        raise ValueError('missing, duplicate or unexpected negative obligation')
    return {'verified': verified, 'errors': errors, 'exit': code, 'expected_rejections': sorted(failed)}


def execute(command: list[str], log: Path, timeout: int) -> tuple[int | None, str]:
    try:
        run = subprocess.Popen(command, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                               text=True, errors='replace', start_new_session=(os.name == 'posix'))
        try:
            text, _ = run.communicate(timeout=timeout)
            code = run.returncode
        except subprocess.TimeoutExpired:
            # The explicit bundle may spawn an SMT solver. Terminate only
            # this case's own isolated process group, not the other jobs.
            if os.name == 'posix':
                try:
                    os.killpg(run.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
            else:
                run.kill()
            text, _ = run.communicate()
            text += '\nCASE TIMED OUT\n'
            code = None
    except OSError as error:
        text = f'Unable to start case: {error}\n'
        code = None
    log.write_text(text)
    print(f'{log.name}: exit={code} log_sha256={sha(text.encode())}', flush=True)
    return code, text


def artifact_version_matches(document: dict, implementation: str) -> bool:
    # The actual source-predicate runners record the tool as verus_version;
    # emitted-guest runners use verifier_version. Both require the same pin.
    key = 'verus_version' if implementation == 'predicate' else 'verifier_version'
    value = document.get(key, '')
    return isinstance(value, str) and f'Version: {VERSION}' in value and 'Toolchain: 1.100.1-x86_64-unknown-linux-gnu' in value


def check_typed_scalar_sidecar_receipt(doc: dict, source_receipt_sha: str) -> bool:
    """A reusable modeled artifact proof is separate from the original proof."""
    try:
        identity = doc['identity']
        exported = doc['producer_export']
        downstream = doc['source_free_downstream']
        results = downstream['results']
        controls = doc['identity_negative_controls']
        return (doc['status'] == 'verified_typed_scalar_sidecar_reuse'
                and doc['ordinary_generated_artifact_unchanged'] is True
                and doc['native_Instance_invoke_refinement'] == 'unproved'
                and identity['original_verified_receipt_sha256'] == source_receipt_sha
                and identity['function']['export'] == 'WideLow'
                and identity['function']['canonical_op'] == 'i32_wrap_i64'
                and set(identity['proof_artifacts']) == {
                    'igata_scalar_proof.vir', 'libigata_scalar_proof.rlib',
                    'wasm_semantics.vir', 'libwasm_semantics.rlib'}
                and exported['exit'] == 0 and exported['verified'] >= 5
                and exported['errors'] == 0 and not exported['diagnostics']
                and set(controls) == {'changed_manifest', 'changed_proof_metadata',
                                      'changed_generated_body', 'changed_input'}
                and all(v == 'rejected_before_import' for v in controls.values())
                and downstream['status'] == 'verified_source_free_sidecar_consumer'
                and downstream['pinned_identity_sha256'] == doc['pinned_identity_sha256']
                and downstream['selected_function'] == identity['function']
                and downstream['model_fuel_two_calls'] == 6
                and artifact_version_matches(downstream, 'compiler')
                and set(results) == {'positive', 'wrong_value', 'wrong_fuel', 'wrong_frame'}
                and results['positive']['exit'] == 0 and results['positive']['verified'] == 1
                and results['positive']['errors'] == 0 and not results['positive']['diagnostics']
                and all(results[k]['exit'] == 1 and results[k]['verified'] == 0
                        and results[k]['errors'] == 1
                        and results[k]['diagnostics'] == ['postcondition not satisfied']
                        for k in ('wrong_value', 'wrong_fuel', 'wrong_frame')))
    except (KeyError, ValueError, TypeError, AttributeError):
        return False


def check_typed_bitcount_sidecar_receipt(doc: dict, parent: dict, parent_sha: str) -> bool:
    try:
        identity=doc['identity']; consumer=doc['consumer']; exported=doc['producer_reproof']
        row=next(f for f in parent['functions'] if f['export']=='HighZerosAlias')
        positive=parent['dispatchers']['0']['results']['positive']
        controls={'manifest_pin','forged_dispatcher_identity_even_with_rehashed_manifest',
                  'input_bytes','ordinary_generated_bytes','proof_artifact_bytes'}
        artifacts={'igata_bitcount_proof.vir','libigata_bitcount_proof.rlib',
                   'typed_control_spec.vir','libtyped_control_spec.rlib'}
        results=consumer['results']
        return (doc['status']=='verified_reusable_named_bitcount_sidecar'
                and parent['status']=='verified_named_typed_bitcount_artifact'
                and identity['schema']=='igata.typed_bitcount.sidecar.v1'
                and identity['original_verified_receipt_sha256']==parent_sha
                and identity['function']['export']=='HighZerosAlias'
                and identity['function']['canonical_op']=='i64_clz'
                and identity['function']['index']==6 and identity['dispatcher_index']==0
                and all(row[k]==v for k,v in identity['function'].items())
                and all(identity[k]==row[k] for k in ('dispatcher_index','func_entry','typed_wrapper_sha256','actual_dispatch_sha256'))
                and all(identity[k]==parent[k] for k in ('input_sha256','decoded_sha256','compiler_sha256','independent_semantics_sha256','ordinary_generated_hashes'))
                and identity['proof_overlay_sha256']==parent['dispatchers']['0']['candidates']['positive']
                and set(identity['proof_artifacts'])==artifacts
                and all(identity['proof_artifacts'][k]==v for k,v in parent['source_artifacts'].items())
                and exported['exit']==0 and exported['verified']==positive['verified']>=31
                and exported['errors']==0 and not exported['diagnostics']
                and len(doc['identity_negative_controls'])==5 and set(doc['identity_negative_controls'])==controls
                and doc['ordinary_guest_untouched'] is True and doc['consumer_producer_source_present'] is False
                and doc['native_Instance_invoke_refinement']=='unproved'
                and consumer['status']=='verified_source_free_typed_bitcount_consumer'
                and consumer['identity_sha256']==doc['identity_sha256']
                and consumer['selected_function']==identity['function'] and consumer['dispatcher_index']==0
                and set(consumer['imported_proof_artifacts'])==artifacts
                and consumer['model_fuel_two_calls']==6 and consumer['model_independent_source_result'] is True
                and consumer['ordinary_native_Instance_invoke_refinement']=='unproved'
                and artifact_version_matches(consumer,'compiler')
                and set(results)=={'positive','wrong_value','wrong_fuel','wrong_frame'}
                and results['positive']['exit']==0 and results['positive']['verified']==1
                and results['positive']['errors']==0 and not results['positive']['diagnostics']
                and all(results[k]['exit']==1 and results[k]['verified']==0 and results[k]['errors']==1
                        and results[k]['diagnostics']==['postcondition not satisfied'] for k in ('wrong_value','wrong_fuel','wrong_frame')))
    except (KeyError,ValueError,TypeError,AttributeError,StopIteration):
        return False


def check_float_reinterpret_receipt(doc: dict) -> bool:
    try:
        names = ('f32_to_i32','i32_to_f32','f64_to_i64','i64_to_f64')
        if not (doc['status'] == 'verified_actual_float_reinterpret'
                and doc['source_export']['exit'] == 0 and doc['source_export']['verified'] == 307
                and doc['source_export']['errors'] == 0
                and set(doc['source_hashes']) == {'wasm_semantics.rs','wasm_memory_state.rs','wasm_call_semantics.rs',
                    'wasm_indirect_calls.rs','wasm_table_state.rs','wasm_atomic_semantics.rs','wasm_float_bits.rs'}
                and all(sha((VERIFICATION/n).read_bytes()) == h for n,h in doc['source_hashes'].items())
                and set(doc['binding_negative_controls']) == {'extra_dispatcher','wrong_export','wrong_target','wrong_typed_wrapper'}
                and set(doc['operators']) == set(names)):
            return False
        for index,name in enumerate(names):
            op = doc['operators'][name]
            results = op['results']
            p = results['positive']
            if not (op['index'] == index and set(results) == {'positive','wrong_value','wrong_fuel'}
                    and set(op['candidates']) == set(results) and len(set(op['candidates'].values())) == 3
                    and p['exit'] == 0 and p['errors'] == 0 and p['verified'] >= 7 and not p['diagnostics']):
                return False
            for case,marker in [('wrong_value','partial_slots(entry,x@)'),('wrong_fuel','rt.limits.fuel==entry_fuel-2')]:
                x = results[case]
                if not (x['exit'] == 1 and x['errors'] == 1 and x['verified'] == p['verified'] - 1
                        and x['diagnostics'] == ['invariant not satisfied at end of loop body']
                        and x['expected_diagnostic'] == ['invariant not satisfied at end of loop body',marker,1]):
                    return False
        return True
    except (KeyError,ValueError,TypeError,AttributeError,OSError):
        return False


def check_i32_extra_receipt(doc: dict, parent: dict, parent_sha: str) -> bool:
    try:
        names = ('sub','or','xor','rotr','shl','shr_u','shr_s')
        if not (doc['status'] == 'verified_remaining_i32_nontrapping'
                and parent['status'] == 'verified_named_typed_control_artifact'
                and doc['reused_source_receipt_sha256'] == parent_sha
                and all(doc[k] == parent[k] for k in ('compiler_sha256','source_export',
                    'source_artifacts','independent_semantics_sha256'))
                and artifact_version_matches(doc,'compiler')
                and set(doc['operators']) == set(names)):
            return False
        for index, name in enumerate(names):
            operator = doc['operators'][name]
            results = operator['results']
            positive = results['positive']
            if not (operator['index'] == index and set(results) == {'positive','wrong_value','wrong_fuel'}
                    and set(operator['candidates']) == set(results)
                    and len(set(operator['candidates'].values())) == 3
                    and positive['exit'] == 0 and positive['errors'] == 0
                    and positive['verified'] >= (9 if name=='shr_s' else 5) and not positive['diagnostics']):
                return False
            marker = ('ensures final_slots(old(x)@,final(x)@)' if index<4 else 'partial_slots(entry,x@)')
            fuel = ('final(rt).limits.fuel==old(rt).limits.fuel-4' if index<4 else 'rt.limits.fuel==entry_fuel-3')
            for mut, required in [('wrong_value',marker),('wrong_fuel',fuel)]:
                result = results[mut]
                heading = 'postcondition not satisfied' if index<4 else 'invariant not satisfied at end of loop body'
                diag_count = 2 if mut=='wrong_fuel' and index<4 else 1
                if not (result['exit'] == 1 and result['errors'] == 1
                        and result['verified'] == positive['verified']-1
                        and result['expected_diagnostic'] == [heading,required,diag_count]
                        and result['diagnostics'] == [heading]*diag_count):
                    return False
        return True
    except (KeyError,ValueError,TypeError,AttributeError,IndexError):
        return False


def check_bitcount_receipt(doc: dict, parent: dict, parent_sha: str) -> bool:
    try:
        names = tuple(f'i{w}_{op}' for w in (32,64) for op in ('clz','ctz','popcnt'))
        if not (doc['status']=='verified_actual_bitcounts'
                and parent['status']=='verified_named_typed_control_artifact'
                and artifact_version_matches(parent,'compiler')
                and doc['reused_source_receipt_sha256']==parent_sha
                and all(doc[k]==parent[k] for k in ('compiler_sha256','source_export',
                    'source_artifacts','independent_semantics_sha256'))
                and doc['bridge_helper_sha256']==sha((VERIFICATION/'bitcount_bridge.rs.in').read_bytes())
                and doc['independent_semantics_sha256']==sha((VERIFICATION/'wasm_semantics.rs').read_bytes())
                and doc['source_export']['exit']==0 and doc['source_export']['errors']==0
                and doc['source_export']['verified']>=164 and set(doc['operators'])==set(names)):
            return False
        for index,name in enumerate(names):
            row=doc['operators'][name]
            results=row['results']
            positive=results['positive']
            if not (row['index']==index and set(results)=={'positive','wrong_value','wrong_fuel'}
                    and set(row['candidates'])==set(results) and len(set(row['candidates'].values()))==3
                    and positive['exit']==0 and positive['errors']==0 and positive['verified']>=31
                    and not positive['diagnostics'] and positive['expected_diagnostic'] is None):
                return False
            for mutant,hint in [('wrong_value','partial_slots(entry,x@)'),('wrong_fuel','rt.limits.fuel==entry_fuel-2')]:
                neg=results[mutant];heading='invariant not satisfied at end of loop body'
                if not (neg['exit']==1 and neg['errors']==1 and neg['verified']==positive['verified']-1
                        and neg['expected_diagnostic']==[heading,hint,1] and neg['diagnostics']==[heading]):
                    return False
        return True
    except (KeyError, ValueError, TypeError, AttributeError, OSError):
        return False


def check_optimizer_terminal_receipt(doc: dict) -> bool:
    try:
        cases = doc['cases']
        counts = {'positive':(178,0,0),'same_wrong_zero':(177,1,1),
                  'same_wrong_pass':(177,1,1),'literal_models_negative':(186,8,8)}
        return (doc['status']=='verified_exact_equal_source_match_and_independent_literal_rule_model'
                and doc['source_sha256']==sha((ROOT/'src/lower/expressions.rs').read_bytes())
                and doc['semantics_sha256']==sha((VERIFICATION/'wasm_semantics.rs').read_bytes())
                and doc['actual_literal_verus_status']=='unsupported_or_pattern_with_match_guard_not_verified'
                and set(cases)==set(counts)
                and doc['positive_verified']==178 and doc['negative_exact_same_cases']==2
                and doc['negative_independent_literal_cases']==8
                and all(cases[k]['verification']=={'verified':n,'errors':errors,'exit':int(errors!=0)}
                        and len(cases[k]['intended_postconditions'])==intended
                        and not cases[k]['other_errors'] for k,(n,errors,intended) in counts.items()))
    except (KeyError,ValueError,TypeError,AttributeError,OSError):
        return False


def check_optimizer_resolve_receipt(doc: dict) -> bool:
    try:
        cases = doc['cases']
        counts = {'wrong_side':2,'slot_loses_word':1,'choice_loses_word':1,
                  'bits_loses_word':1,'constant_corrupted':1,'i64_slot_truncated':1}
        return (doc['status'] == 'verified_actual_resolve_projected_values_and_read_dependencies'
                and doc['source_sha256'] == sha((ROOT/'src/lower/expressions.rs').read_bytes())
                and doc['template_sha256'] == sha((VERIFICATION/'optimizer_resolve_template.rs').read_bytes())
                and set(cases) == {'positive',*counts}
                and len({x['body_sha256'] for x in cases.values()}) == 7
                and cases['positive']['body_sha256'] == doc['body_sha256']
                and cases['positive']['verification'] == {'verified':3,'errors':0,'exit':0}
                and cases['positive']['intended_rejections'] == 0 and cases['positive']['other_errors'] == 0
                and doc['positive_verified'] == 3 and doc['negative_cases'] == 6
                and doc['intended_negative_postconditions'] == 7
                and all(cases[k]['verification'] == {'verified':2,'errors':1,'exit':1}
                        and cases[k]['other_errors'] == 0 and cases[k]['intended_rejections'] == n
                        and len(cases[k]['expected_postconditions']) == n for k,n in counts.items()))
    except (KeyError,ValueError,TypeError,AttributeError,OSError):
        return False


def check_optimizer_emit_threshold_receipt(doc: dict) -> bool:
    try:
        from verify_optimizer_emit_threshold import extract, generated, FLUSH, EXPECTED_COUNTER_SITES, DEFAULT
        raw=(ROOT/'src/lower/expressions.rs').read_bytes()
        template=(VERIFICATION/'optimizer_emit_threshold.rs.in').read_text()
        prefix,fallback=extract(raw)
        variants={'positive':(prefix,fallback,None,0),'wrong_threshold':(prefix.replace('== 16','== 15',1),fallback,'emit_prologue',2),
                  'wrong_increment':(prefix.replace('+= 1','+= 2',1),fallback,'emit_prologue',1),
                  'wrong_barrier_result':(prefix,fallback.replace('Ok(false)','Ok(true)',1),'emit_fallback',1)}
        cases=doc['cases']
        return (doc['status']=='verified_actual_projected_emit_counter_and_fallback'
                and doc['source_sha256']==sha(raw) and doc['template_sha256']==sha(template.encode())
                and doc['prologue_sha256']==sha(prefix.encode()) and doc['fallback_sha256']==sha(fallback.encode())
                and doc['flush_source_body_sha256']==sha(FLUSH.encode())
                and doc['default_shape_sha256']==sha(DEFAULT.encode()) and doc['counter_source_sites']==EXPECTED_COUNTER_SITES
                and doc['positive_verified']==3 and doc['negative_cases']==3 and doc['intended_negative_postconditions']==4
                and doc['ordinary_cargo_or_runtime_changes'] is False and set(cases)==set(variants)
                and all(cases[k]['candidate_sha256']==sha(generated(template,x,y).encode())
                        and cases[k]['verification']=={'verified':3 if not n else 2,'errors':int(bool(n)),'exit':int(bool(n))}
                        and cases[k]['intended_function']==fn and cases[k]['intended_diagnostic_count']==n
                        and cases[k]['other_errors']==0 for k,(x,y,fn,n) in variants.items()))
    except (KeyError,ValueError,TypeError,AttributeError,OSError):
        return False


def check_typed_division_receipt(doc: dict, parent: dict, parent_sha: str) -> bool:
    try:
        return (artifact_version_matches(doc,'compiler') and artifact_version_matches(parent,'compiler')
                and doc['status']=='verified_named_typed_division_artifact'
                and parent['status']=='verified_named_typed_control_artifact'
                and doc['reused_source_receipt_sha256']==parent_sha
                and all(doc[k]==parent[k] for k in ('compiler_sha256','source_export','source_artifacts','independent_semantics_sha256'))
                and doc['independent_semantics_sha256']==sha((VERIFICATION/'wasm_semantics.rs').read_bytes())
                and doc['input_sha256']==sha(bytes.fromhex((VERIFICATION/'typed_division_demo.wasm.hex').read_text()))
                and [(f['export'],f['canonical_op'],f['dispatcher_index']) for f in doc['functions']]==[
                    ('NarrowQuot','i32_div_u',0),('NarrowRem','i32_rem_u',1),('SignedNarrow','i32_div_s',2),
                    ('WideQuot','i64_div_u',3),('WideRem','i64_rem_u',4),('SignedWide','i64_div_s',5),('AgainNarrow','i32_div_u',0)]
                and len(doc['binding_negative_controls'])==7)
    except (KeyError,ValueError,TypeError,AttributeError,OSError):
        return False


def check_typed_division_sidecar_receipt(doc: dict, parent: dict, parent_sha: str) -> bool:
    try:
        i=doc['identity']; c=doc['consumer']; p=doc['producer_reproof']
        f=parent['functions'][5]; d=parent['dispatchers']['5']; rs=c['results']
        names={'positive','wrong_zero','wrong_overflow','wrong_value','wrong_fuel','wrong_frame'}
        files={'igata_division_proof.vir','libigata_division_proof.rlib','typed_control_spec.vir','libtyped_control_spec.rlib'}
        return (doc['status']=='verified_reusable_named_signed_division_sidecar'
                and doc['ordinary_guest_untouched'] is True and doc['consumer_producer_source_present'] is False
                and doc['native_Instance_invoke_refinement']=='unproved'
                and i['schema']=='igata.typed_division.sidecar.v1' and i['original_verified_receipt_sha256']==parent_sha
                and i['function']['export']=='SignedWide' and i['function']['canonical_op']=='i64_div_s'
                and all(i['function'][k]==f[k] for k in ('index','export','canonical_op','opcode','input_bits','result_bits','arity','body_sha256'))
                and i['dispatcher_index']==5 and all(i[k]==f[k] for k in ('dispatcher_index','func_entry','typed_export_wrapper_sha256','actual_dispatch_sha256'))
                and all(i[k]==d[k] for k in ('actual_native_binary_body_sha256','selected_native_projection_sha256'))
                and i['proof_overlay_sha256']==d['candidates']['positive']
                and all(i[k]==parent[k] for k in ('input_sha256','decoded_sha256','compiler_sha256','independent_semantics_sha256','ordinary_generated_hashes'))
                and set(i['proof_artifacts'])==files and set(c['imported_proof_artifacts'])==files
                and c['identity_sha256']==doc['identity_sha256'] and c['selected_function']==i['function']
                and c['dispatcher_index']==5 and c['native_Instance_invoke_refinement']=='unproved'
                and c['status']=='verified_source_free_named_signed_division_consumer' and artifact_version_matches(c,'compiler')
                and p['exit']==0 and p['verified']==16 and p['errors']==0
                and set(doc['identity_negative_controls'])=={'manifest_pin','forged_dispatcher_identity_even_with_rehashed_manifest','input_bytes','ordinary_generated_bytes','proof_artifact_bytes'}
                and len(doc['identity_negative_controls'])==5
                and set(rs)==names and set(c['consumer_sources'])==names
                and rs['positive']['exit']==0 and rs['positive']['verified']==1 and rs['positive']['errors']==0 and rs['positive']['diagnostics']==[]
                and all(rs[k]['exit']==1 and rs[k]['verified']==0 and rs[k]['errors']==1
                        and rs[k]['diagnostics']==['postcondition not satisfied'] for k in names-{'positive'}))
    except (KeyError,ValueError,TypeError,AttributeError,OSError,IndexError):
        return False


def check_typed_store_receipt(doc: dict, parent: dict, parent_sha: str, kind: str) -> bool:
    '''Require exact source export and each admitted real dispatcher and mutant.'''
    try:
        if kind not in ('memory','global'):
            return False
        functions = doc['functions']
        target = doc['dispatchers']['0']
        results = target['results']
        wrong = 'wrong_store' if kind == 'memory' else 'wrong_global'
        if not (doc['status'] == 'verified_named_typed_store_artifact'
                and parent['status'] == 'verified_named_typed_control_artifact'
                and doc['reused_verified_source_receipt_sha256'] == parent_sha
                and all(doc[k] == parent[k] for k in ('compiler_sha256',
                    'independent_semantics_sha256', 'source_artifacts', 'source_export'))
                and doc['source_export']['exit'] == 0 and doc['source_export']['errors'] == 0
                and doc['source_export']['verified'] >= 164
                and artifact_version_matches(doc, 'compiler')
                and doc['module']['kind'] == kind+'_roundtrip'
                and [(fn['export'],fn['dispatcher_index']) for fn in functions] ==
                    [('First',0),('Second',0)]
                and set(doc['dispatchers']) == {'0'}
                and set(doc['binding_negative_controls']) == {'wrong_export_index_rejected',
                    'wrong_func_target_rejected','wrong_typed_export_execute_rejected','extra_dispatcher_rejected'}
                and set(results) == {'positive',wrong,'wrong_fuel'}
                and set(target['candidates']) == set(results)
                and len(set(target['candidates'].values())) == 3
                and results['positive']['exit'] == 0 and results['positive']['errors'] == 0
                and results['positive']['verified'] >= (16 if kind == 'memory' else 5)
                and all(results[k]['exit'] == 1 and results[k]['errors'] == 1
                        and results[k]['verified'] == results['positive']['verified'] - 1
                        and results[k]['expected_diagnostic'] for k in (wrong,'wrong_fuel'))):
            return False
        if kind == 'memory':
            return (not results['positive']['diagnostic_headings']
                    and set(target['native_helper_hashes']) == {'effective_address','checked_window',
                        'load_u32_at','store_u32_at','load_u32_from','store_u32_to'}
                    and results[wrong]['diagnostic_headings'] == ['assertion failed']
                    and set(results['wrong_fuel']['diagnostic_headings']) <=
                    {'postcondition not satisfied','invariant not satisfied at end of loop body'}
                    and 1 <= len(results['wrong_fuel']['diagnostic_headings']) <= 2)
        return (not results['positive']['diagnostics'] and not target['native_helper_hashes']
                and all(results[k]['diagnostics'] == ['invariant not satisfied at end of loop body']
                        and results[k]['expected_diagnostic'][1] == 'rt.globals@ == written_globals(entry_globals, entry[0])'
                        for k in (wrong,'wrong_fuel')))
    except (KeyError, ValueError, TypeError, AttributeError, IndexError):
        return False


def check_countdown_failure_frame_receipt(doc: dict, parent: dict, prior: dict) -> bool:
    '''Check the exact compositional predecessor, artifact, and both raw-slot controls.'''
    try:
        results = doc['results']
        return (check_countdown_failure_receipt(prior, parent)
                and doc['status'] == 'verified_exact_countdown_failure_frame'
                and all(doc[key] == prior[key] for key in (
                    'input_sha256', 'compiler_sha256', 'selected_function',
                    'ordinary_generated_hashes', 'source_artifacts'))
                and doc['prior_failure_overlay_sha256'] == prior['candidate_hashes']['positive']
                and set(doc['candidate_hashes']) == {'positive', 'wrong_exit_temporary', 'wrong_raw_argument'}
                and len(set(doc['candidate_hashes'].values())) == 3
                and set(results) == set(doc['candidate_hashes'])
                and results['positive']['exit'] == 0 and results['positive']['verified'] >= 7
                and results['positive']['errors'] == 0 and not results['positive']['diagnostics']
                and all(results[k]['exit'] == 1 and results[k]['errors'] == 1
                        and results[k]['verified'] == results['positive']['verified'] - 1
                        and 1 <= len(results[k]['diagnostics']) <= 2
                        and set(results[k]['diagnostics']) == {'assertion failed'}
                        and results[k]['marker'] == 'assert(failure_exact_frame(entry,x@,fuel0));'
                        for k in ('wrong_exit_temporary', 'wrong_raw_argument')))
    except (KeyError, ValueError, TypeError, AttributeError, StopIteration):
        return False


def check_countdown_failure_receipt(doc: dict, parent: dict) -> bool:
    """Refine the exact selected actual countdown, not an unrelated artifact."""
    try:
        function = next(f for f in parent['functions'] if f['export'] == 'RepeatUntilZero')
        results = doc['results']
        return (doc['status'] == 'verified_exact_countdown_failure_fuel_and_progress'
                and parent['status'] == 'verified_named_typed_control_artifact'
                and doc['input_sha256'] == parent['input_sha256']
                and doc['compiler_sha256'] == parent['compiler_sha256']
                and doc['selected_function'] == function
                and doc['ordinary_generated_hashes'] == parent['ordinary_generated_hashes']
                and doc['source_artifacts'] == parent['source_artifacts']
                and doc['source_model_sha256'] == parent['independent_semantics_sha256']
                and doc['actual_existing_overlay_sha256'] == function['candidates']['positive']
                and set(results) == {'positive', 'wrong_remaining', 'wrong_progress'}
                and results['positive']['exit'] == 0 and results['positive']['verified'] >= 7
                and results['positive']['errors'] == 0 and not results['positive']['diagnostics']
                and all(results[k]['exit'] == 1 and results[k]['errors'] == 1
                        and results[k]['verified'] == results['positive']['verified'] - 1
                        and 1 <= len(results[k]['diagnostics']) <= 2
                        and set(results[k]['diagnostics']) == {expected}
                        and results[k]['marker']
                        for k, expected in [('wrong_remaining','postcondition not satisfied'),
                                            ('wrong_progress','assertion failed')]))
    except (KeyError, ValueError, TypeError, AttributeError, StopIteration):
        return False


def matching_temporal_receipt(prefix: str, data: dict) -> tuple[dict, str]:
    """Select a receipt for the exact full source pin and proof artifact.

    A committed local proof receipt's Git commit can differ from the main
    integration commit, but every admitted source/model/fragment/overlay
    hash must match. Preserve historical receipts instead of replacing them.
    """
    fields = ('source_pin', 'worker_model_sha256', 'negative_sha256', 'template_sha256',
              'publish_sha256', 'consume_sha256', 'prepare_sha256', 'wait_model_sha256',
              'upstream_verified', 'igata_model_verified')
    for path in sorted((VERIFICATION / 'tla').glob(prefix + '_*_evidence.json')):
        expected = json.loads(path.read_text())
        if expected.get('status') != data.get('status'):
            continue
        p1, p2 = expected.get('igata_source_pin', {}), data.get('igata_source_pin', {})
        if {k:v for k,v in p1.items() if k != 'commit'} != {k:v for k,v in p2.items() if k != 'commit'}:
            continue
        if data.get('upstream', {}).get('sources') != expected.get('upstream', {}).get('sources'):
            continue
        if any(data.get(k) != expected.get(k) for k in fields):
            continue
        cases, wanted = data.get('cases', {}), expected.get('cases', {})
        if set(cases) != set(wanted):
            continue
        if any({k:v for k,v in cases[name].items() if k != 'log_sha256'}
                != {k:v for k,v in wanted[name].items() if k != 'log_sha256'} for name in wanted):
            continue
        return expected, path.relative_to(ROOT).as_posix()
    raise ValueError('no tracked temporal receipt matches exact source and proof hashes')


# Recorded historic sidecar evidence is distinct from the live artifact and
# ordinary Cargo registry: the historical generated guest is not supplied in
# CI and is never silently replaced or regenerated here.
HISTORICAL_W03_SIDECAR_SHA = 'bb64e86ccd97692a0375a753ff01191c38380ea3ee3aa324c32535d8222e9ef4'
HISTORICAL_W03_SIDECAR_SOURCES = {'generate_w03_discriminant.py': '8ffef5550dd85d28343bd68244ce430ca3b6ed4032ba28b2aa2f7fd25dc0d00e', 'test_w03_discriminant_generator.py': '9c778a660580be4e3c2dfad1b8f2845dfacfc1c23dc1b94ccec491e52bd6b5cd', 'bundle_w03_discriminant.py': 'c736921955c3a54d90d5da93042944c9f05e3860792f5048208728e73cdf2b87', 'w03_discriminant_sidecar_consumer.rs': 'f0deb87d4aea552e1dc43c330e027c33d3d8253740ea89b4f1660fb45389bc83', 'w03_discriminant_sidecar_consumer_negative.rs': '4e23fd491ea20e9d31ac6aaf3c2ba165463231a8cf3ca6d8dfaeb662a52a4986'}


def check_recorded_w03_sidecar(doc: dict) -> bool:
    try:
        if doc['source_sha256'] != HISTORICAL_W03_SIDECAR_SOURCES:
            return False
        if any(sha((VERIFICATION/name).read_bytes()) != digest for name,digest in HISTORICAL_W03_SIDECAR_SOURCES.items()):
            return False
        origin = sha((VERIFICATION/'w03_discriminant_origin.json').read_bytes())
        manifest = doc['package_manifest']
        if (doc['original_origin_manifest_sha256'] != origin or manifest['origin_sha256'] != origin
                or manifest['crate'] != 'igata_w03_tag_proof'
                or manifest['generated_lib_sha256'] != '943253157cbff5f8e8e0bf84568079f8132f766413b5d19105ec4afe0e3d7e84'
                or sha(doc['actual_generated_producer_source'].encode()) != manifest['producer_sha256']
                or manifest['producer_sha256'] != '9566b267e1815a2e55499a89702de3eaf464ec1156db89f97929cfb053492d0f'
                or sha((json.dumps(manifest,indent=2)+'\n').encode()) != doc['package_manifest_sha256']
                or doc['package_manifest_sha256'] != 'b2451692e50d158fec123581c77731424f2c58e17350704eb3651b681c15276b'
                or set(manifest['artifacts']) != {'igata_w03_tag_proof.vir','libigata_w03_tag_proof.rlib'}
                or set(doc['source_free_directory']) != set(manifest['artifacts']) | {'w03_discriminant_sidecar_consumer.rs','w03_discriminant_sidecar_consumer_negative.rs'}
                or not doc['consumer_input_unchanged_before_after']):
            return False
        results=doc['verification']
        if set(results) != {'auto_producer','sourcefree_client','false_client'}:
            return False
        specs=[('auto_producer',3,0,0,manifest['producer_sha256']),
               ('sourcefree_client',2,0,0,HISTORICAL_W03_SIDECAR_SOURCES['w03_discriminant_sidecar_consumer.rs']),
               ('false_client',0,1,1,HISTORICAL_W03_SIDECAR_SOURCES['w03_discriminant_sidecar_consumer_negative.rs'])]
        for name,verified,errors,exit_code,digest in specs:
            a=results[name];raw=a['raw_output']
            if (a['source_sha256'] != digest or sha(raw.encode()) != a['raw_sha256']
                    or SUMMARY.findall(raw) != [(str(verified),str(errors))] or a['exit'] != exit_code
                    or a['guard'] is not None):
                return False
            categories=[e for e in ERROR.findall(raw) if not e.startswith('aborting due to ')]
            if categories != (['postcondition not satisfied'] if errors else []):
                return False
            if errors and (LOCATION.findall(raw) != [('w03_discriminant_sidecar_consumer_negative.rs','7','13')]
                           or 'failed this postcondition' not in raw):
                return False
        if doc['negative_client'] != {'name':'incorrect_consumer_256_requires_two_bytes','line':7,'column':13}:
            return False
        if set(doc['negative_controls']) != {'stale_emitted_identity','changed_input_type','extra_body_statement','changed_threshold','extra_function','different_identifier_same_shape','stale_bundle_identity','modified_vir','extra_source','different_producer_with_own_digest'}:
            return False
        hardened=doc['final_hardened_package_checks']
        return (hardened['exact_prior_manifest_and_all_four_client_files_unchanged'] is True
                and hardened['stale_digest']=='stale proof identity' and hardened['modified_vir']=='modified proof artifact'
                and hardened['extra_source']=='unexpected bundle contents'
                and hardened['different_producer_even_with_its_own_digest']=='wrong producer profile')
    except (KeyError, ValueError, TypeError, OSError, AttributeError):
        return False


SPAN_RECORDED_ORIGIN_MARKER = 'recorded span and mutant bytes match (actual guest not supplied)'

HISTORICAL_DEBIT_SIDECAR_SHA='0e8c4e26f8efab10da0ef69da0ea32672f39f242d588e3e0100cde8a75459f5e'
HISTORICAL_DEBIT_SOURCE_PINS={'generate_w03_debit.py': '020583b0ddd5e1564738ad7c4625b6631c52b35092044876448e2011e669e87b', 'w03_debit_sidecar_consumer.rs': 'ae0d3acc2243475d907830fd8948ebf0e6d562918b61575e15014268d09714bf', 'w03_debit_sidecar_consumer_negative.rs': '04795df69b18d3a5429c88796134cb25b2cbe7bb31b751befb755200c89b1ff1', 'check_w03_debit.py': 'e119136097fb1b6e6d0d38c6b181db811a4d37a8cca9409a32fb4dbbc558cb96', 'w03_debit_evidence.json': 'fe4b97c47a2232679cf22846bcdfe3008cf0ea60db6f8735bb93383065bccc7a', 'w03_discriminant_origin.json': '78cc69332219a52e561e3eb8e4fe74cc29798f3b30c0161145799deeb81ad40f'}


def check_recorded_debit_sidecar(doc: dict)->bool:
    try:
        if doc['source_sha256']!=HISTORICAL_DEBIT_SOURCE_PINS or any(sha((VERIFICATION/n).read_bytes())!=h for n,h in HISTORICAL_DEBIT_SOURCE_PINS.items()):return False
        m=doc['manifest'];plan=doc['plan']
        if m['plan']!=plan or sha((json.dumps(m,sort_keys=True,separators=(',',':'))+'\n').encode())!=doc['manifest_sha256'] or doc['manifest_sha256']!='4c7da1591034a1d8a0ff9bcb1fe9ae0398a60d2449cf2d59d0f9e4a9436e5b2d':return False
        expected={**m['artifacts'],'w03_debit_sidecar_consumer.rs':HISTORICAL_DEBIT_SOURCE_PINS['w03_debit_sidecar_consumer.rs'],'w03_debit_sidecar_consumer_negative.rs':HISTORICAL_DEBIT_SOURCE_PINS['w03_debit_sidecar_consumer_negative.rs']}
        if set(m['artifacts'])!={'igata_w03_debit_proof.vir','libigata_w03_debit_proof.rlib'} or doc['source_free_pre']!=expected or doc['source_free_post']!=expected:return False
        cases=[('producer',8,0,plan['producer']),('consumer',1,0,expected['w03_debit_sidecar_consumer.rs']),('negative',0,2,expected['w03_debit_sidecar_consumer_negative.rs'])]
        for k,num,err,digest in cases:
            a=doc['runs'][k];raw=a['raw_output']
            if a['source_sha256']!=digest or sha(raw.encode())!=a['raw_sha256'] or SUMMARY.findall(raw)!=[(str(num),str(err))] or a['exit']!=int(bool(err)) or a['guard'] is not None:return False
            if [x for x in ERROR.findall(raw) if not x.startswith('aborting due to ')]!=['postcondition not satisfied']*err:return False
            if err and (LOCATION.findall(raw)!=[('w03_debit_sidecar_consumer_negative.rs','8','13'),('w03_debit_sidecar_consumer_negative.rs','14','13')] or raw.count('failed this postcondition')!=2):return False
        return set(doc['controls'])=={'wrong-early-return', 'stale-manifest', 'producer-source-in-inventory', 'same-shape-unknown-identity', 'different-self-consistent-producer', 'changed-vir-digest', 'extra-state-write', 'stale-runtime', 'stale-lib', 'immutable-reference', 'unknown-error-binding'} and doc['expected_negative_spans']==[{'name': 'incorrect_failed_charge_resets_state', 'line': 8, 'col': 13}, {'name': 'incorrect_failed_charge_is_overflow', 'line': 14, 'col': 13}]
    except (KeyError, ValueError, TypeError, OSError, AttributeError):return False


HISTORICAL_NUMBER_SIDECAR_SHA='8a91cabeabecfac1bf4d8958e451415fbfbf6456446acd9c865149dcaeb3f842'
HISTORICAL_NUMBER_SOURCE_PINS={'generate_w03_number.py': 'd6da47a87e9cde212a6fedf8dd11a8012427de2742f332eba2e7076ad931d5dd', 'w03_number_sidecar_consumer.rs': 'f1d5e2e12bec6753def99830dd60be160dc8fdd52751ed0fc12315115513243c', 'w03_number_sidecar_consumer_negative.rs': 'ed1a64064cc2ebd6ea35925e6803a90ddecf71aaf34427f183212176316ff3de', 'check_w03_number.py': '35ce84cd0fd980b0a0a1272d3bbaeebdbe9c28f65389d5771208d1ed31f49c1d', 'w03_number.rs': '535991b93e3b6d44dd4937922d5f913a531cda142ec884a273d9d04d96ac24e5', 'w03_seed_frame.rs': 'a7ff96aded651f217ba0bd85d696bbd4d6b05204a8078e3940d0d0429add7724', 'w03_number_evidence.json': 'c6b7ca08418163e74819183690c05a54a918d5601467506ff80aceef975ae299'}
HISTORICAL_NUMBER_PLAN={'compiler': '857ebf38f57307fec4c620a89bb443563279f35fe747cfd1309aaed11078fded', 'crate': 'igata_w03_number_proof', 'emitted_lib': '943253157cbff5f8e8e0bf84568079f8132f766413b5d19105ec4afe0e3d7e84', 'fragment': 'b16f3796a193bc0070049d3d8fcffa2f3dca77232943e98dbc0e5ed142b4fde8', 'math_source': 'a7ff96aded651f217ba0bd85d696bbd4d6b05204a8078e3940d0d0429add7724', 'max_slice_len': 8, 'producer': 'ae86710f75e6e59a4d7c453f2f5f110a1b2986c6a37343d32ed0691eed952383', 'result_bits': 64, 'wasm': 'f9f4b3b2f8b907be157cdce6dad90c9bb83621ba1b7ac789b070a45cec9e61da'}
HISTORICAL_NUMBER_CONTROLS=['wrong-emission', 'capacity-nine', 'nonzero-fill', 'different-endian', 'wrong-slice-type', 'extra-statement', 'renamed-same-grammar', 'stale-bundle', 'changed-proof-identity', 'producer-source-in-client', 'wrong-self-consistent-math']


def check_recorded_number_sidecar(doc):
    try:
        if doc['source_sha256']!=HISTORICAL_NUMBER_SOURCE_PINS or any(sha((VERIFICATION/n).read_bytes())!=h for n,h in HISTORICAL_NUMBER_SOURCE_PINS.items()):return False
        if doc['plan']!=HISTORICAL_NUMBER_PLAN or doc['controls']!=HISTORICAL_NUMBER_CONTROLS:return False
        m=doc['manifest']; canonical=(json.dumps(m,sort_keys=True,separators=(',',':'))+'\n').encode()
        if m['schema']!=1 or m['plan']!=HISTORICAL_NUMBER_PLAN or sha(canonical)!=doc['manifest_sha256'] or doc['manifest_sha256']!='7438ba84669911a5619fc15d99019924a98606e58ae297d85a292c7644dca052':return False
        arts={'igata_w03_number_proof.vir':'b0df4d059f10a613eef48c192be5afdb14d1f00229baa39821856a221c9a82a1','libigata_w03_number_proof.rlib':'4f9b13d07764bfcce1c1d78cf46e66c64fec68b25fbe975120fc2bd748e70172'}
        if m['artifacts']!=arts:return False
        expected={**arts,'w03_number_sidecar_consumer.rs':HISTORICAL_NUMBER_SOURCE_PINS['w03_number_sidecar_consumer.rs'],'w03_number_sidecar_consumer_negative.rs':HISTORICAL_NUMBER_SOURCE_PINS['w03_number_sidecar_consumer_negative.rs']}
        if doc['source_free_pre']!=expected or doc['source_free_post']!=expected or doc['files_bytes']!={'w03_number_sidecar_consumer_negative.rs':368,'w03_number_sidecar_consumer.rs':651,'libigata_w03_number_proof.rlib':51944,'igata_w03_number_proof.vir':70749}:return False
        if doc['initial_failure']['rlib_present'] is not False or doc['initial_failure']['partial_vir']['sha256']==arts['igata_w03_number_proof.vir']:return False
        if set(doc['runs'])!={'initial_producer','producer','consumer','negative'}:return False
        cases=[('initial_producer',15,1,1,'e86852ec9c4fcb049a53eff50e8e679769fbbc20c39d915ab190512b982b0e04'),('producer',17,0,0,HISTORICAL_NUMBER_PLAN['producer']),('consumer',2,0,0,expected['w03_number_sidecar_consumer.rs']),('negative',0,2,1,expected['w03_number_sidecar_consumer_negative.rs'])]
        for key,verified,errs,code,source_sha in cases:
            q=doc['runs'][key];raw=q['raw_output']
            if q['source_sha256']!=source_sha or q['exit']!=code or q['guard'] is not None or sha(raw.encode())!=q['raw_sha256'] or SUMMARY.findall(raw)!=[(str(verified),str(errs))]:return False
            kinds=ERROR.findall(raw)
            if key=='negative':
                if kinds!=['precondition not satisfied','postcondition not satisfied','aborting due to 2 previous errors'] or LOCATION.findall(raw)!=[('w03_number_sidecar_consumer_negative.rs','6','5'),('producer.rs','43','13'),('w03_number_sidecar_consumer_negative.rs','9','13')] or raw.count('failed precondition')!=1 or raw.count('failed this postcondition')!=1:return False
            elif key=='initial_producer':
                if kinds!=['postcondition not satisfied','aborting due to 1 previous error'] or LOCATION.findall(raw)!=[('producer.rs','47','13')]:return False
            elif kinds:return False
        return True
    except (KeyError,TypeError,ValueError,OSError):return False


HISTORICAL_NUMBER_CALLERS_SHA='ed9b7fd53430c0b8c3a4f095ac962f442a2a47c519a9511a5ff1d4696da7bcf4'
HISTORICAL_NUMBER_CALLERS_SOURCE_PINS={'w03_number_callers.rs': '1ef0d03349fb9fcd793e62a444d21879b845df0a422f6e17667679ae40e15b2f', 'w03_number_callers_negative.rs': '49404af5f82f9ada2e20f1b4bd64f6e9ad3648d896cf11a4dd8f8efa2aa834bd', 'check_w03_number_callers.py': '18ec77a76378a279dd1df858fd082a7426e5af1c10e0c70ffc4a41bd1044a0a5', 'w03_number.rs': '535991b93e3b6d44dd4937922d5f913a531cda142ec884a273d9d04d96ac24e5', 'w03_discriminant.rs': '1a9622bd51c96946f7cf79726a232c73dc8a9c48c428b56d0d5e3128a664e349', 'w03_seed_frame.rs': 'a7ff96aded651f217ba0bd85d696bbd4d6b05204a8078e3940d0d0429add7724'}
HISTORICAL_NUMBER_CALLERS_INVENTORY={'number_call_lines': [1083, 1091, 1092, 1094], 'load_call_lines': [1078, 1087, 1316, 1768, 2031, 4527, 5692, 6142], 'word_widths_in_static_sig_tables': [4], 'complete_manifest_sha256': '4c5c7ef4c0f3f867dba05ae9b9508d2b4a8f540c13f761b130e37cf8d5835cf9', 'source_file': 'src/lib.rs', 'source_sha256': '943253157cbff5f8e8e0bf84568079f8132f766413b5d19105ec4afe0e3d7e84', 'wasm': 'f9f4b3b2f8b907be157cdce6dad90c9bb83621ba1b7ac789b070a45cec9e61da', 'compiler': '857ebf38f57307fec4c620a89bb443563279f35fe747cfd1309aaed11078fded', 'receipt': 'docs/verification-evidence/w03-env-children-experiment/existing-compiler-receipt.json', 'receipt_revision': 'dcde5beb1d9c8a9f966d5154d595dacf6c9dbceb4a2538b2d22f12eb95391bb8', 'receipt_sha256': 'eea5dc6a56a99b4553143ea739f4e3caac021f22397115a043d8d618aa0850d2'}


def check_recorded_number_callers(doc):
    try:
        if doc['source_sha256']!=HISTORICAL_NUMBER_CALLERS_SOURCE_PINS or any(sha((VERIFICATION/n).read_bytes())!=h for n,h in HISTORICAL_NUMBER_CALLERS_SOURCE_PINS.items()):return False
        inv=doc['actual_historical_source_inventory']
        if inv!=HISTORICAL_NUMBER_CALLERS_INVENTORY or sha((ROOT/inv['receipt']).read_bytes())!=inv['receipt_sha256']:return False
        return True
    except (KeyError,TypeError,ValueError,OSError):return False


HISTORICAL_REALLOC_SHA='414002374f8e1c4c16f4e0b30d649f727693114f74bd3d0f1f9d3c874ca731b8'
HISTORICAL_REALLOC_SOURCE_PINS={'w03_realloc_slots.rs': '3e06df93676e3d6b9bf93508e43e4f496746bdfaa9a76e1ae9e10d84b3b617c2', 'w03_realloc_slots_negative.rs': 'fc0f287d4e5ce0e5c7a58944af49a5199afd1218e3d4f23cbf1f07e239fbb703', 'w03_realloc_slots_witness.rs': '5f420e411e0927d329aa41fde1d138c431ac35dda5777412a97f287b8e28620e', 'check_w03_realloc_slots.py': '4243ffcd5a58f63d6bb0ca773d5631d616614f877af3a3200e50e70f06b611de', 'wasm_semantics.rs': '2ed7fd9cdec92660fa598584b51f7400864e20b0530a875e8bfbb85c2b064076'}
HISTORICAL_REALLOC_ORIGIN={'verified_ordinary_historical_tree': True, 'exact_byte_count': 213, 'opcodes': ['Instr::LocalGet(2)', 'Instr::I32Const(1)', 'Instr::I32Sub', 'Instr::I32Add', 'Instr::I32Const(0)', 'Instr::LocalGet(2)', 'Instr::I32Sub', 'Instr::I32And', 'Instr::ExtraControl(ExtraControlOp::LocalTee(4))', 'Instr::LocalGet(3)', 'Instr::I32Add'], 'mutants': 3, 'manifest_sha256': '4c5c7ef4c0f3f867dba05ae9b9508d2b4a8f540c13f761b130e37cf8d5835cf9', 'receipt_path': 'docs/verification-evidence/w03-env-children-experiment/existing-compiler-receipt.json', 'receipt_revision': 'dcde5beb1d9c8a9f966d5154d595dacf6c9dbceb4a2538b2d22f12eb95391bb8', 'receipt_sha256': 'eea5dc6a56a99b4553143ea739f4e3caac021f22397115a043d8d618aa0850d2', 'compiler_sha256': '857ebf38f57307fec4c620a89bb443563279f35fe747cfd1309aaed11078fded', 'wat_path': 'tests/guests/preview2-env-children.wat', 'wat_sha256': 'f9f4b3b2f8b907be157cdce6dad90c9bb83621ba1b7ac789b070a45cec9e61da', 'guest_rust_file': 'src/part0.rs', 'part_sha256': 'ea6c80c41129a7ee749ba25d982a0610bbbb69cb040a713614a00d24790f2414', 'intervals': {'f3': [632, 845], 'f8': [2916, 3129]}, 'rust_block_sha256': '68d1c3bebafcfd2e7607cb36acd90e3ec728e459d4cecc783cb0c54d8f2bfb2a'}


def check_recorded_realloc_origin(doc):
    try:
        if doc['source_sha256']!=HISTORICAL_REALLOC_SOURCE_PINS or any(sha((VERIFICATION/n).read_bytes())!=h for n,h in HISTORICAL_REALLOC_SOURCE_PINS.items()):return False
        inv=doc['historical_provenance']
        if inv!=HISTORICAL_REALLOC_ORIGIN or sha((ROOT/inv['wat_path']).read_bytes())!=inv['wat_sha256'] or sha((ROOT/inv['receipt_path']).read_bytes())!=inv['receipt_sha256']:return False
        return True
    except (KeyError,TypeError,ValueError,OSError):return False


def check_recorded_realloc_contract(doc):
    try:
        pins=doc['source_sha256']
        expected={'generate_w03_realloc_contract.py','w03_realloc_contract.rs','w03_realloc_contract_consumer.rs','w03_realloc_contract_consumer_negative.rs','w03_realloc_slots.rs','wasm_semantics.rs','check_w03_realloc_slots.py'}
        if set(pins)!=expected or any(sha((VERIFICATION/n).read_bytes())!=h for n,h in pins.items()):return False
        controls=doc['derivation']['controls']
        if len(controls)!=15 or len(set(controls))!=15 or doc['derivation']['overlay_sha256']!=pins['w03_realloc_contract.rs']:return False
        for kind,name,count,code in [('overlay_verifier','w03_realloc_contract.rs',184,0),('client_verifier','w03_realloc_contract_consumer.rs',186,0),('negative_verifier','w03_realloc_contract_consumer_negative.rs',186,1)]:
            run=doc[kind];target=VERIFICATION/name;raw=run['raw_output']
            if run['source']!=name or run['source_sha256']!=pins[name] or sha(raw.encode())!=run['raw_sha256'] or run['exit']!=code or run['expected_exit']!=code or run['guard'] is not None:return False
            # Recorded run from the proof directory used basenames. Only map
            # these exact diagnostic path spellings for the common parser.
            log=raw.replace('--> '+name+':','--> '+str(target)+':').replace('::: w03_realloc_contract.rs:','::: '+str(VERIFICATION/'w03_realloc_contract.rs')+':')
            result=checked_summary(code,log,target,target.read_text(),bool(code),count)
            if result['verified']!=count:return False
        return doc['strict_negative_sites']==[['7','5'],['11','13'],['15','13']]
    except (KeyError,TypeError,ValueError,OSError):return False


def check_recorded_countdown_batch(doc):
    try:
        pins=doc['files_sha256'];expected={'generate_countdown_batch_fragment.py','wasm_countdown_batch_fragment.rs','wasm_countdown_batch_fragment_negative.rs','wasm_countdown_derived.rs','wasm_semantics.rs','generate_countdown_loop_invariant.py','wasm_countdown_derived_evidence.json'}
        if set(pins)!=expected or any(sha((VERIFICATION/n).read_bytes())!=h for n,h in pins.items()):return False
        origin=doc['origin'];shape=doc['shape_and_erasure']
        if sha((VERIFICATION/'countdown_initial_evidence.json').read_bytes())!=origin['tracked_historical_receipt_sha256'] or origin['new_compilation_or_ordinary_run'] is not False or origin['matching_historical_provenance_fields']!=13:return False
        if shape['positive_sha256']!=pins['wasm_countdown_batch_fragment.rs'] or shape['negative_sha256']!=pins['wasm_countdown_batch_fragment_negative.rs'] or len(shape['rejects'])!=16 or len(set(shape['rejects']))!=16 or shape['historical_fragment_sha256']!=origin['checked_fragment'][2]:return False
        for kind,name,count,code in [('positive','wasm_countdown_batch_fragment.rs',170,0),('negative','wasm_countdown_batch_fragment_negative.rs',174,1)]:
            run=doc[kind];raw=run['raw_output'];target=VERIFICATION/name
            if run['source']!=name or run['source_sha256']!=pins[name] or sha(raw.encode())!=run['raw_sha256'] or run['exit']!=code or run['guard'] is not None:return False
            projected=raw.replace('--> '+name+':','--> '+str(target)+':')
            if checked_summary(code,projected,target,target.read_text(),bool(code),count)['verified']!=count:return False
        return [(x['name'],x['line'],x['column']) for x in doc['strict_negative_assertions']]==list(HISTORICAL_BATCH_ASSERTION_NEGATIVES['wasm_countdown_batch_fragment_negative.rs'][1])
    except (KeyError,TypeError,ValueError,OSError):return False


def check_recorded_countdown_dispatch(doc):
    try:
        pins={**doc['source_sha256'],**doc['template_source_sha256']}
        if any(sha((VERIFICATION/n).read_bytes())!=h for n,h in pins.items()):return False
        parent=json.loads((VERIFICATION/'wasm_countdown_batch_fragment_evidence.json').read_bytes())
        if doc['historical_origin']!=parent['origin'] or len(doc['source_to_emitted_schedule']['separate_schedule_rejections'])!=7:return False
        for kind,name,code in [('positive','wasm_countdown_dispatch_frame.rs',0),('negative','wasm_countdown_dispatch_frame_negative.rs',1)]:
            run=doc[kind];raw=run['raw_output'];target=VERIFICATION/name
            if run['source']!=name or run['source_sha256']!=pins[name] or sha(raw.encode())!=run['raw_sha256'] or run['exit']!=code or run['guard'] is not None:return False
            if checked_summary(code,raw.replace('--> '+name+':','--> '+str(target)+':'),target,target.read_text(),bool(code),175)['verified']!=175:return False
        return [(x['function'],x['line'],x['column']) for x in doc['strict_negative_postconditions']]==list(HISTORICAL_PUBLIC_CLIENT_NEGATIVES['wasm_countdown_dispatch_frame_negative.rs'][1])
    except (KeyError,TypeError,ValueError,OSError):return False


def proof_suite(args: argparse.Namespace) -> int:
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=False)
    version = subprocess.check_output([str(args.verus), '--version'], text=True).strip()
    if f'Version: {VERSION}' not in version or 'Toolchain: 1.100.1-x86_64-unknown-linux-gnu' not in version:
        raise ValueError('unexpected Verus or proof Rust toolchain version')
    receipt = {'scope': 'registered source and actual-artifact obligations only; not a whole compiler proof',
               'verus_version': version,
               'revision': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
               'compiler_sha256': sha(args.igata_bin.read_bytes()),
               'source': {}, 'artifacts': {}}
    positive = VERIFICATION / 'wasm_semantics.rs'
    # Each composition includes older theorems, but has distinct new negative
    # files and an independent minimum. Do not count them toward the base gate.
    extensions = [
        (VERIFICATION / 'wasm_memory_state.rs', 179, [
            (VERIFICATION / 'wasm_memory_state_negative.rs', 8),
            (VERIFICATION / 'wasm_memory_growth_negative.rs', 9),
        ]),
        (VERIFICATION / 'wasm_call_semantics.rs', 206, [
            (VERIFICATION / 'wasm_call_semantics_negative.rs', 10),
            (VERIFICATION / 'wasm_call_trace_negative.rs', 6),
        ]),
        (VERIFICATION / 'wasm_indirect_calls.rs', 228, [
            (VERIFICATION / 'wasm_indirect_calls_negative.rs', 8),
            (VERIFICATION / 'wasm_indirect_activation_negative.rs', 9),
        ]),
        (VERIFICATION / 'wasm_table_state.rs', 252, [
            (VERIFICATION / 'wasm_table_state_negative.rs', 10),
            (VERIFICATION / 'wasm_table_bulk_negative.rs', 10),
        ]),
        (VERIFICATION / 'wasm_atomic_semantics.rs', 275, [
            (VERIFICATION / 'wasm_atomic_word_negative.rs', 10),
            (VERIFICATION / 'wasm_atomic_state_negative.rs', 10),
        ]),
        (VERIFICATION / 'wasm_float_bits.rs', 307, [
            (VERIFICATION / 'wasm_float_bits_negative.rs', 10),
            (VERIFICATION / 'wasm_float_nan_negative.rs', 7),
            (VERIFICATION / 'wasm_float_state_negative.rs', 8),
        ]),
        (VERIFICATION / 'wasm_float_numeric.rs', 346, [
            (VERIFICATION / 'wasm_float_numeric_negative.rs', 10),
            (VERIFICATION / 'wasm_float_numeric_special_negative.rs', 10),
            (VERIFICATION / 'wasm_float_numeric_state_negative.rs', 6),
        ]),
        (VERIFICATION / 'wasm_float_rounding.rs', 370, [
            (VERIFICATION / 'wasm_float_rounding_negative.rs', 8),
        ]),
        (VERIFICATION / 'wasm_float_arithmetic.rs', 381, [(VERIFICATION / 'wasm_float_arithmetic_negative.rs', 10)]),
        (VERIFICATION / 'wasm_float_rounding_total.rs', 383, [(VERIFICATION / 'wasm_float_rounding_total_negative.rs', 9)]),
        (VERIFICATION / 'wasm_float_conversion.rs', 413, [(VERIFICATION / 'wasm_float_conversion_negative.rs', 10)]),
        (VERIFICATION / 'wasm_float_integral.rs', 426, [(VERIFICATION / 'wasm_float_integral_negative.rs', 8)]),
        (VERIFICATION / 'wasm_float_sqrt.rs', 402, [(VERIFICATION / 'wasm_float_sqrt_negative.rs', 8)]),
        (VERIFICATION / 'wasm_float_arithmetic_total.rs', 398, [(VERIFICATION / 'wasm_float_arithmetic_total_negative.rs', 7)]),
        (VERIFICATION / 'wasm_simd_bytes.rs', 182, [(VERIFICATION / 'wasm_simd_bytes_negative.rs', 10), (VERIFICATION / 'wasm_simd_state_negative.rs', 5)]),
        (VERIFICATION / 'wasm_simd_integer.rs', 199, [(VERIFICATION / 'wasm_simd_integer_negative.rs', 10)]),
        (VERIFICATION / 'wasm_simd_shift.rs', 220, [(VERIFICATION / 'wasm_simd_shift_negative.rs', 8)]),
        (VERIFICATION / 'wasm_simd_memory.rs', 191, [(VERIFICATION / 'wasm_simd_memory_negative.rs', 10)]),
        (VERIFICATION / 'wasm_simd_mixed_memory_steps.rs',199,[(VERIFICATION / 'wasm_simd_mixed_memory_steps_negative.rs',8)]),
        (VERIFICATION / 'wasm_simd_mixed_typed_ref_steps.rs',218,[(VERIFICATION / 'wasm_simd_mixed_typed_ref_steps_negative.rs',9)]),
        (VERIFICATION / 'wasm_simd_resolved_ref_memory_chain.rs',230,[(VERIFICATION / 'wasm_simd_resolved_ref_memory_chain_negative.rs',9)]),
        (VERIFICATION / 'wasm_simd_resolved_ref_memory_concat.rs',236,[(VERIFICATION / 'wasm_simd_resolved_ref_memory_concat_negative.rs',7)]),
        (VERIFICATION / 'wasm_simd_extended_load.rs', 202, [(VERIFICATION / 'wasm_simd_extended_load_negative.rs', 10)]),
        (VERIFICATION / 'wasm_simd_resolved_extended_load.rs',427,[(VERIFICATION / 'wasm_simd_resolved_extended_load_negative.rs',10)]),
        (VERIFICATION / 'wasm_simd_float.rs', 410, [(VERIFICATION / 'wasm_simd_float_negative.rs', 8)]),
        (VERIFICATION / 'wasm_simd_float_unique.rs', 418, [(VERIFICATION / 'wasm_simd_float_unique_basic_negative.rs', 3)]),
        (VERIFICATION / 'wasm_simd_float_unique_ordinary.rs', 423, [(VERIFICATION / 'wasm_simd_float_unique_ordinary_negative.rs', 1)]),
        (VERIFICATION / 'wasm_simd_float_misc_whole.rs', 430, [(VERIFICATION / 'wasm_simd_float_misc_whole_basic_negative.rs', 7)]),
        (VERIFICATION / 'wasm_simd_float_misc_whole_neg_bridge.rs', 433, [(VERIFICATION / 'wasm_simd_float_misc_whole_neg_bridge_negative.rs', 1)]),
        (VERIFICATION / 'wasm_simd_float_pseudo_minmax.rs', 425, [(VERIFICATION / 'wasm_simd_float_pseudo_minmax_negative.rs', 5)]),
        (VERIFICATION / 'wasm_simd_float_pseudo_minmax_steps.rs',429,[(VERIFICATION / 'wasm_simd_float_pseudo_minmax_steps_negative.rs',7)]),
        (VERIFICATION / 'wasm_simd_float_relaxed_minmax.rs', 438, [(VERIFICATION / 'wasm_simd_float_relaxed_minmax_negative.rs', 7)]),
        (VERIFICATION / 'wasm_simd_float_misc_steps.rs',448,[(VERIFICATION / 'wasm_simd_float_misc_steps_negative.rs',9)]),
        (VERIFICATION / 'wasm_simd_float_scalar_steps.rs',422,[(VERIFICATION / 'wasm_simd_float_scalar_steps_negative.rs',9)]),
        (VERIFICATION / 'wasm_simd_mixed_relation_steps.rs',430,[(VERIFICATION / 'wasm_simd_mixed_relation_steps_negative.rs',9)]),
        (VERIFICATION / 'wasm_simd_float_relaxed_fma_finite.rs', 425, [(VERIFICATION / 'wasm_simd_float_relaxed_fma_finite_negative.rs', 7)]),
        (VERIFICATION / 'wasm_simd_float_relaxed_fma_divergence.rs', 434, [(VERIFICATION / 'wasm_simd_float_relaxed_fma_divergence_negative.rs', 5)]),
        (VERIFICATION / 'wasm_simd_float_relaxed_fma_full.rs', 437, [(VERIFICATION / 'wasm_simd_float_relaxed_fma_full_negative.rs', 8)]),
        (VERIFICATION / 'wasm_simd_float_relation_steps.rs',450,[(VERIFICATION / 'wasm_simd_float_relation_steps_negative.rs',10)]),
        (VERIFICATION / 'wasm_simd_float_relaxed_trunc.rs', 464, [(VERIFICATION / 'wasm_simd_float_relaxed_trunc_negative.rs', 8)]),
        (VERIFICATION / 'wasm_simd_float_numeric_steps.rs',473,[(VERIFICATION / 'wasm_simd_float_numeric_steps_negative.rs',9)]),
        (VERIFICATION / 'wasm_simd_unary_relation_projection.rs',5,[(VERIFICATION / 'wasm_simd_unary_relation_projection_negative.rs',8)]),
        (VERIFICATION / 'wasm_simd_relaxed_select.rs', 194, [(VERIFICATION / 'wasm_simd_relaxed_select_negative.rs', 9)]),
        (VERIFICATION / 'wasm_simd_select_steps.rs',201,[(VERIFICATION / 'wasm_simd_select_steps_negative.rs',7)]),
        (VERIFICATION / 'wasm_simd_relaxed_q15.rs', 215, [(VERIFICATION / 'wasm_simd_relaxed_q15_basic_negative.rs', 8)]),
        (VERIFICATION / 'wasm_simd_relaxed_dot_pair.rs',232,[(VERIFICATION / 'wasm_simd_relaxed_dot_pair_negative.rs',8)]),
        (VERIFICATION / 'wasm_simd_relaxed_dot_add.rs',244,[(VERIFICATION / 'wasm_simd_relaxed_dot_add_negative.rs',8)]),
        (VERIFICATION / 'wasm_simd_standard_dot.rs',253,[(VERIFICATION / 'wasm_simd_standard_dot_negative.rs',4)]),
        (VERIFICATION / 'wasm_simd_integer_unary_avg.rs',208,[(VERIFICATION / 'wasm_simd_integer_unary_avg_negative.rs',8)]),
        (VERIFICATION / 'wasm_simd_integer_unary_avg_steps.rs',213,[(VERIFICATION / 'wasm_simd_integer_unary_avg_steps_negative.rs',6)]),
        (VERIFICATION / 'wasm_simd_integer_reductions.rs',209,[(VERIFICATION / 'wasm_simd_integer_reductions_negative.rs',7)]),
        (VERIFICATION / 'wasm_simd_integer_reduction_steps.rs',212,[(VERIFICATION / 'wasm_simd_integer_reduction_steps_negative.rs',6)]),
        (VERIFICATION / 'wasm_simd_integer_width_ops.rs',246,[(VERIFICATION / 'wasm_simd_integer_width_ops_negative.rs',8)]),
        (VERIFICATION / 'wasm_simd_integer_width_steps.rs',253,[(VERIFICATION / 'wasm_simd_integer_width_steps_negative.rs',6)]),
        (VERIFICATION / 'wasm_simd_bitwise.rs',190,[(VERIFICATION / 'wasm_simd_bitwise_negative.rs',6)]),
        (VERIFICATION / 'wasm_simd_bitwise_steps.rs',195,[(VERIFICATION / 'wasm_simd_bitwise_steps_negative.rs',6)]),
        (VERIFICATION / 'wasm_simd_relaxed_int_steps.rs',265,[(VERIFICATION / 'wasm_simd_relaxed_int_steps_negative.rs',8)]),
        (VERIFICATION / 'wasm_simd_relaxed_q15_choice_bridge.rs', 217, [(VERIFICATION / 'wasm_simd_relaxed_q15_choice_bridge_negative.rs', 1)]),
        (VERIFICATION / 'wasm_simd_float_integral.rs', 434, [(VERIFICATION / 'wasm_simd_float_integral_negative.rs', 5)]),
        (VERIFICATION / 'wasm_simd_float_integral_whole.rs', 447, [(VERIFICATION / 'wasm_simd_float_integral_whole_negative.rs', 4)]),
        (VERIFICATION / 'wasm_simd_float_int_convert.rs', 457, [(VERIFICATION / 'wasm_simd_float_int_convert_negative.rs', 6)]),
        (VERIFICATION / 'wasm_simd_float_width.rs', 454, [(VERIFICATION / 'wasm_simd_float_width_negative.rs', 6)]),
        (VERIFICATION / 'wasm_simd_float_width_steps.rs',465,[(VERIFICATION / 'wasm_simd_float_width_steps_negative.rs',6)]),
        (VERIFICATION / 'wasm_simd_float_sqrt.rs', 409, [(VERIFICATION / 'wasm_simd_float_sqrt_basic_negative.rs', 4)]),
        (VERIFICATION / 'wasm_simd_float_sqrt_ordinary.rs', 414, [(VERIFICATION / 'wasm_simd_float_sqrt_ordinary_negative.rs', 1)]),
        (VERIFICATION / 'wasm_simd_float_sqrt_whole.rs', 422, [(VERIFICATION / 'wasm_simd_float_sqrt_whole_negative.rs', 4)]),
        (VERIFICATION / 'wasm_simd_float_sqrt_steps.rs',433,[(VERIFICATION / 'wasm_simd_float_sqrt_steps_negative.rs',6)]),
        (VERIFICATION / 'w03_seed_frame.rs', 4, [(VERIFICATION / 'w03_seed_frame_negative.rs', 3)]),
        (VERIFICATION / 'w03_string_frame.rs', 9, [(VERIFICATION / 'w03_string_frame_negative.rs', 3)]),
        (VERIFICATION / 'w03_child_memories.rs', 13, [(VERIFICATION / 'w03_child_memories_negative.rs', 3)]),
        (VERIFICATION / 'w03_utf8_scalar.rs', 18, [(VERIFICATION / 'w03_utf8_scalar_negative.rs', 4)]),
        (VERIFICATION / 'w03_utf8_text.rs', 35, [(VERIFICATION / 'w03_utf8_text_negative.rs', 3)]),
        (VERIFICATION / 'w03_argument_list.rs', 42, [(VERIFICATION / 'w03_argument_list_negative.rs', 3)]),
        (VERIFICATION / 'w03_utf16_scalar.rs', 23, [(VERIFICATION / 'w03_utf16_scalar_negative.rs', 4)]),
        (VERIFICATION / 'w03_utf16le_stream.rs', 34, [(VERIFICATION / 'w03_utf16le_stream_negative.rs', 4)]),
        (VERIFICATION / 'w03_string_lift.rs', 45, [(VERIFICATION / 'w03_string_lift_negative.rs', 4)]),
        (VERIFICATION / 'w03_utf16_ascii.rs', 42, [(VERIFICATION / 'w03_utf16_ascii_negative.rs', 4)]),
        (VERIFICATION / 'w03_latin1.rs', 43, [(VERIFICATION / 'w03_latin1_negative.rs', 4)]),
        (VERIFICATION / 'w03_number_callers.rs', 22, [(VERIFICATION / 'w03_number_callers_negative.rs', 4)]),
        (VERIFICATION / 'w03_number_tree.rs',30,[(VERIFICATION / 'w03_number_tree_negative.rs',7)]),
        (VERIFICATION / 'wasm_copy_elision.rs',168,[(VERIFICATION / 'wasm_copy_elision_negative.rs',5)]),
        (VERIFICATION / 'wasm_copy_versions.rs',180,[(VERIFICATION / 'wasm_copy_versions_negative.rs',5)]),
        (VERIFICATION / 'wasm_copy_sequence.rs',187,[(VERIFICATION / 'wasm_copy_sequence_negative.rs',6)]),
        (VERIFICATION / 'wasm_store_windows.rs',176,[(VERIFICATION / 'wasm_store_windows_negative.rs',6)]),
        (VERIFICATION / 'wasm_store_window_meter.rs',188,[(VERIFICATION / 'wasm_meter_schedule_negative.rs',5)]),
        (VERIFICATION / 'wasm_copy_sequence_meter.rs',197,[]),
        (VERIFICATION / 'wasm_countdown_derived.rs',168,[(VERIFICATION / 'wasm_countdown_derived_negative.rs',4)]),
        (VERIFICATION / 'wasm_countdown_batch_fragment.rs',170,[(VERIFICATION / 'wasm_countdown_batch_fragment_negative.rs',3)]),
        (VERIFICATION / 'wasm_countdown_dispatch_frame.rs',175,[(VERIFICATION / 'wasm_countdown_dispatch_frame_negative.rs',3)]),
        (VERIFICATION / 'wasm_contiguous_fill.rs',176,[(VERIFICATION / 'wasm_contiguous_fill_negative.rs',5)]),
        (VERIFICATION / 'wasm_contiguous_fill_wrap.rs',185,[(VERIFICATION / 'wasm_contiguous_fill_wrap_negative.rs',5)]),
        (VERIFICATION / 'wasm_exception_semantics.rs', 169, [(VERIFICATION / 'wasm_exception_semantics_negative.rs', 10)]),
        (VERIFICATION / 'wasm_gc_refs.rs', 12, [(VERIFICATION / 'wasm_gc_refs_negative.rs', 9)]),
        (VERIFICATION / 'wasm_gc_ref_control.rs', 18, [(VERIFICATION / 'wasm_gc_ref_control_negative.rs', 7)]),
        (VERIFICATION / 'wasm_gc_heap.rs', 180, [(VERIFICATION / 'wasm_gc_heap_negative.rs', 10)]),
        (VERIFICATION / 'wasm_gc_heap_preservation.rs', 185, [(VERIFICATION / 'wasm_gc_heap_preservation_negative.rs', 5)]),
        (VERIFICATION / 'wasm_gc_array_bulk.rs', 187, [(VERIFICATION / 'wasm_gc_array_bulk_negative.rs', 8)]),
        (VERIFICATION / 'wasm_gc_array_preservation.rs', 194, [(VERIFICATION / 'wasm_gc_array_preservation_negative.rs', 3)]),
        (VERIFICATION / 'wasm_branch_constants_positive.rs', 164, [
            (VERIFICATION / 'wasm_branch_constants_negative.rs', 4),
        ]),
    ]
    extension_negative_paths = {p for _, _, group in extensions for p, _ in group}
    negatives = sorted(p for p in VERIFICATION.glob('wasm_*_negative.rs')
                       if p not in extension_negative_paths)
    for _, _, group in extensions:
        for path, minimum_negatives in group:
            count = len(expected_negative_functions(path, path.read_text()))
            if (((path.name in NAMED_NEGATIVE_SOURCES or path.name in GENERIC_SOURCE_NEGATIVES) and count != minimum_negatives)
                    or count < minimum_negatives):
                raise ValueError('missing independent extension negative source obligations: ' + path.name)
    total_negatives = sum(sum(name.startswith('incorrect_') for _, name in source_functions(path.read_text())) for path in negatives)
    if len(negatives) < 12 or total_negatives < MIN_NEGATIVE_OBLIGATIONS:
        raise ValueError('missing registered negative source files or obligations')
    sidecar_path = VERIFICATION/'w03_discriminant_sidecar_evidence.json'
    sidecar_bytes = sidecar_path.read_bytes()
    sidecar_ok = sha(sidecar_bytes) == HISTORICAL_W03_SIDECAR_SHA and check_recorded_w03_sidecar(json.loads(sidecar_bytes))
    receipt['recorded_historical_sidecars'] = {'w03_discriminant': {
        'scope':'historical producer/export and source-free consumer recorded receipt; artifacts not rebuilt, not a live solver/ordinary run',
        'receipt_sha256':sha(sidecar_bytes), 'status':'recorded_receipt_pass' if sidecar_ok else 'fail'}}
    debit_sidecar_bytes=(VERIFICATION/'w03_debit_sidecar_evidence.json').read_bytes()
    debit_sidecar_ok=sha(debit_sidecar_bytes)==HISTORICAL_DEBIT_SIDECAR_SHA and check_recorded_debit_sidecar(json.loads(debit_sidecar_bytes))
    receipt['recorded_historical_sidecars']['w03_debit']={'scope':'recorded historical source-free chained component allocation budget receipt only; no binary artifact/replay','receipt_sha256':sha(debit_sidecar_bytes),'status':'recorded_receipt_pass' if debit_sidecar_ok else 'fail'}
    number_bytes=(VERIFICATION/'w03_number_sidecar_evidence.json').read_bytes()
    number_sidecar_ok=sha(number_bytes)==HISTORICAL_NUMBER_SIDECAR_SHA and check_recorded_number_sidecar(json.loads(number_bytes))
    receipt['recorded_historical_sidecars']['w03_number']={'scope':'recorded historical bounded numerical helper and source-free client only; no binaries/replay/fresh/native proof','receipt_sha256':sha(number_bytes),'status':'recorded_receipt_pass' if number_sidecar_ok else 'fail'}
    success = sidecar_ok and debit_sidecar_ok and number_sidecar_ok
    # Source files always run, including a failing positive model. Each
    # negative requires its corresponding independent model and exact location.
    pending_positive = VERIFICATION / 'optimizer_pending.rs'
    pending_negative = VERIFICATION / 'optimizer_pending_negative.rs'
    if sum(name.startswith('incorrect_') for _, name in source_functions(pending_negative.read_text())) < MIN_PENDING_NEGATIVES:
        raise ValueError('missing pending optimizer negative proof obligations')
    # Keep the stricter Wasm source minimum distinct from the independent
    # pending-expression model; neither can compensate for the other.
    source_cuts = [(p, p != positive, MIN_SOURCE_OBLIGATIONS) for p in [positive, *negatives]]
    for path, minimum, group in extensions:
        source_cuts.append((path, False, minimum))
        source_cuts.extend((negative, True, minimum) for negative, _ in group)
    source_cuts.extend([(pending_positive, False, MIN_PENDING_OBLIGATIONS), (pending_negative, True, MIN_PENDING_OBLIGATIONS)])
    state_positive = VERIFICATION / 'optimizer_state.rs'
    state_negative = VERIFICATION / 'optimizer_state_negative.rs'
    if sum(name.startswith('incorrect_') for _, name in source_functions(state_negative.read_text())) < 8:
        raise ValueError('missing abstract optimizer state negative obligations')
    source_cuts.extend([(state_positive, False, 25), (state_negative, True, 25)])
    reduction_positive = VERIFICATION / 'optimizer_reduction_state.rs'
    reduction_negative = VERIFICATION / 'optimizer_reduction_state_negative.rs'
    if sum(name.startswith('incorrect_') for _, name in source_functions(reduction_negative.read_text())) < 7:
        raise ValueError('missing independent reduction-state negative obligations')
    source_cuts.extend([(reduction_positive, False, 28), (reduction_negative, True, 28)])
    # Historical executable fragment only; the retained full ordinary tree
    # is not regenerated here. Recheck recorded bytes/ghost erasure and
    # exact mutant edits before the two local-source Verus cases.
    historical_pos = VERIFICATION / 'w03_discriminant.rs'
    historical_neg = VERIFICATION / 'w03_discriminant_negative.rs'
    if len(expected_negative_functions(historical_neg, historical_neg.read_text())) != 3:
        raise ValueError('historical executable mutation count mismatch')
    checker = VERIFICATION / 'check_w03_discriminant.py'
    checker_code, checker_log = execute([sys.executable, '-B', str(checker)], out/'w03-discriminant-origin.log', args.case_timeout)
    checker_ok = checker_code == 0 and checker_log.strip() == 'recorded bytes and ghost/negative overlays checked (actual tree not supplied)'
    receipt['historical_executable_fragments'] = {'w03_discriminant': {
        'scope': 'recorded historical emitted fragment and exact ghost erasure only; no fresh emitted tree or native implementation proof',
        'origin_checker_sha256': sha(checker.read_bytes()), 'origin_log_sha256': sha(checker_log.encode()),
        'origin_exit': checker_code, 'status': 'recorded_origin_pass' if checker_ok else 'fail'}}
    success = success and checker_ok
    source_cuts.extend([(historical_pos, False, 3), (historical_neg, True, 3)])
    debit_pos = VERIFICATION / 'w03_debit.rs'
    debit_neg = VERIFICATION / 'w03_debit_negative.rs'
    if len(expected_negative_functions(debit_neg, debit_neg.read_text())) != 3:
        raise ValueError('historical component work-budget debit mutation count mismatch')
    debit_checker = VERIFICATION / 'check_w03_debit.py'
    debit_code, debit_log = execute([sys.executable, '-B', str(debit_checker)], out/'w03-debit-origin.log', args.case_timeout)
    debit_ok = debit_code == 0 and debit_log.strip() == 'recorded erasure, support declarations and exact executable mutations matched; no guest supplied'
    receipt['historical_executable_fragments']['w03_debit'] = {
        'scope':'historical component work/allocation budget helper, not Wasm instruction fuel or native Instance; no fresh emitted tree',
        'origin_checker_sha256':sha(debit_checker.read_bytes()), 'origin_log_sha256':sha(debit_log.encode()),
        'origin_exit':debit_code, 'status':'recorded_origin_pass' if debit_ok else 'fail'}
    success = success and debit_ok
    # The separate mutation crate contains one extra true constant obligation.
    source_cuts.extend([(debit_pos, False, 7), (debit_neg, True, 8)])
    span_pos = VERIFICATION/'w03_span.rs'; span_neg=VERIFICATION/'w03_span_negative.rs'
    if len(expected_negative_functions(span_neg,span_neg.read_text()))!=3:raise ValueError('historical span mutation count mismatch')
    span_checker=VERIFICATION/'check_w03_span.py'
    span_code,span_log=execute([sys.executable,'-B',str(span_checker)],out/'w03-span-origin.log',args.case_timeout)
    span_ok=span_code==0 and span_log.strip()==SPAN_RECORDED_ORIGIN_MARKER
    receipt['historical_executable_fragments']['w03_span']={'scope':'historical admitted positive-alignment local span arithmetic, not native memory/caller/refinement','origin_checker_sha256':sha(span_checker.read_bytes()),'origin_log_sha256':sha(span_log.encode()),'origin_exit':span_code,'status':'recorded_origin_pass' if span_ok else 'fail'}
    success=success and span_ok
    source_cuts.extend([(span_pos,False,9),(span_neg,True,10)])
    number_pos=VERIFICATION/'w03_number.rs'; number_neg=VERIFICATION/'w03_number_negative.rs'
    if len(expected_negative_functions(number_neg,number_neg.read_text()))!=3:raise ValueError('historical number mutation count mismatch')
    number_checker=VERIFICATION/'check_w03_number.py'
    number_code,number_log=execute([sys.executable,'-B',str(number_checker)],out/'w03-number-origin.log',args.case_timeout)
    number_ok=number_code==0 and number_log.strip()=='recorded historical helper, contract erasure and mutation identities checked'
    receipt['historical_executable_fragments']['w03_number']={'scope':'historical nested load-number helper, len<=8, trusted std specs, no fresh/native/caller proof','origin_checker_sha256':sha(number_checker.read_bytes()),'origin_log_sha256':sha(number_log.encode()),'origin_exit':number_code,'status':'recorded_origin_pass' if number_ok else 'fail'}
    success=success and number_ok
    source_cuts.extend([(number_pos,False,14),(number_neg,True,14)])
    callers_bytes=(VERIFICATION/'w03_number_callers_evidence.json').read_bytes()
    callers_ok=sha(callers_bytes)==HISTORICAL_NUMBER_CALLERS_SHA and check_recorded_number_callers(json.loads(callers_bytes))
    receipt['historical_executable_fragments']['w03_number_callers']={'scope':'recorded exact historical lexical caller inventory only; actual generated guest not replayed and normalized frame source proof conditional','receipt_sha256':sha(callers_bytes),'status':'recorded_origin_pass' if callers_ok else 'fail'}
    success=success and callers_ok
    realloc_bytes=(VERIFICATION/'w03_realloc_slots_evidence.json').read_bytes()
    realloc_doc=json.loads(realloc_bytes);realloc_ok=sha(realloc_bytes)==HISTORICAL_REALLOC_SHA and check_recorded_realloc_origin(realloc_doc)
    realloc_checker=VERIFICATION/'check_w03_realloc_slots.py'
    realloc_code,realloc_log=execute([sys.executable,'-B',str(realloc_checker)],out/'w03-realloc-origin.log',args.case_timeout)
    import ast
    try:realloc_mark=ast.literal_eval(realloc_log.strip())
    except (ValueError,SyntaxError):realloc_mark=None
    realloc_ok=realloc_ok and realloc_code==0 and realloc_mark=={'verified_ordinary_historical_tree':False,'exact_byte_count':213,'opcodes':HISTORICAL_REALLOC_ORIGIN['opcodes'],'mutants':3}
    receipt['historical_executable_fragments']['w03_realloc_slots']={'scope':'recorded f3/f8 213-byte slice, WAT11 opcode decode, exact full input and canonical witness mutations; no fresh historical guest replay or native whole function/fuel proof','receipt_sha256':sha(realloc_bytes),'origin_log_sha256':sha(realloc_log.encode()),'origin_exit':realloc_code,'status':'recorded_origin_pass' if realloc_ok else 'fail'}
    success=success and realloc_ok
    copy_bytes=(VERIFICATION/'wasm_copy_elision_evidence.json').read_bytes();copy_doc=json.loads(copy_bytes)
    copy_pins=copy_doc['source_sha256'];copy_ok=sha(copy_bytes)=='abfec2cef53d3ee95a2942ccdc04199635b242a2f80e4a035e4e9a892332ce2b' and all(sha((VERIFICATION/n).read_bytes())==h for n,h in copy_pins.items())
    copy_code,copy_log=execute([sys.executable,'-B',str(VERIFICATION/'check_wasm_copy_elision.py')],out/'copy-elision-origin.log',args.case_timeout)
    try:copy_mark=ast.literal_eval(copy_log.strip())
    except (ValueError,SyntaxError):copy_mark=None
    copy_ok=copy_ok and copy_code==0 and copy_mark=={'optimizer_source':'4873a7190574a238b7251d3aafa8381e025957230f289c02f61ebe7770e6e864','copies_lines_14_to_76':'f9127919f999a3a9c61aba622cfacfd0fff318979da119194e397814783033f9','model':'2ed7fd9cdec92660fa598584b51f7400864e20b0530a875e8bfbb85c2b064076'}
    receipt['historical_executable_fragments']['copy_elision']={'scope':'exact optimizer copies source branch and independent two-step endpoint math under live typed equality, not actual optimizer map selection/intermediate equivalence/fuel/native','receipt_sha256':sha(copy_bytes),'origin_log_sha256':sha(copy_log.encode()),'origin_exit':copy_code,'status':'recorded_origin_pass' if copy_ok else 'fail'}
    success=success and copy_ok
    versions_bytes=(VERIFICATION/'wasm_copy_versions_evidence.json').read_bytes();versions_doc=json.loads(versions_bytes)
    versions_ok=copy_ok and sha(versions_bytes)=='44174a012d10e64f6362e1cf009066f672959ee8d5b01572fa11d15b06cb6261' and all(sha((VERIFICATION/n).read_bytes())==h for n,h in versions_doc['source_sha256'].items())
    receipt['historical_executable_fragments']['copy_versions']={'scope':'exact optimizer source anchor and abstract versioned alias/liveness trace, not actual map or whole pass proof','receipt_sha256':sha(versions_bytes),'status':'recorded_origin_pass' if versions_ok else 'fail'}
    success=success and versions_ok
    seq_bytes=(VERIFICATION/'wasm_copy_sequence_evidence.json').read_bytes();seq_doc=json.loads(seq_bytes)
    seq_ok=versions_ok and sha(seq_bytes)=='f18eb9ef133767fe82e29e8a75507e3a8fd00aa897abcf4bb60f2b1f42a9304e' and all(sha((VERIFICATION/n).read_bytes())==h for n,h in seq_doc['source_sha256'].items())
    receipt['historical_executable_fragments']['copy_sequence']={'scope':'exact optimizer source anchor and abstract certified multi-pair finite endpoint relation, not actual map/certificate native construction or fuel','receipt_sha256':sha(seq_bytes),'status':'recorded_origin_pass' if seq_ok else 'fail'}
    success=success and seq_ok
    store_bytes=(VERIFICATION/'wasm_store_windows_evidence.json').read_bytes();store_doc=json.loads(store_bytes)
    fold_bytes=(ROOT/'src/fold.rs').read_bytes();fold_lines=fold_bytes.splitlines(True)
    fold_anchors={'complete_optimizer':sha(fold_bytes),'live_or_barrier_and_branches_86_133':sha(b''.join(fold_lines[85:133])),'dead_store_100_109':sha(b''.join(fold_lines[99:109])),'set_get_126_133':sha(b''.join(fold_lines[125:133]))}
    store_ok=copy_ok and sha(store_bytes)=='3cd3adeb33f919c99dd0749e5394f8b52f519e2d74f5fe2d2863787ab7ea4e72' and fold_anchors==store_doc['source_anchor_sha256'] and all(sha((VERIFICATION/n).read_bytes())==h for n,h in store_doc['source_sha256'].items())
    receipt['historical_executable_fragments']['store_windows']={'scope':'exact optimizer source anchors, independent typed two-step endpoint math with different intermediate observation; no actual optimizer visitor/fuel/native','receipt_sha256':sha(store_bytes),'status':'recorded_origin_pass' if store_ok else 'fail'}
    success=success and store_ok
    meter_bytes=(VERIFICATION/'wasm_meter_schedule_evidence.json').read_bytes();meter_doc=json.loads(meter_bytes)
    lower=(ROOT/'src/lower.rs').read_bytes();runtime_src=(ROOT/'src/runtime.rs').read_bytes()
    lower_lines=lower.splitlines(True);runtime_lines=runtime_src.splitlines(True)
    meter_anchors={'src/lower.rs':sha(lower),'src/runtime.rs':sha(runtime_src),'lower_504_522':sha(b''.join(lower_lines[503:522])),'lower_584_592':sha(b''.join(lower_lines[583:592])),'runtime_505_530':sha(b''.join(runtime_lines[504:530]))}
    meter_ok=store_ok and seq_ok and sha(meter_bytes)=='d5724f1a74a5346e82bf07c65defae00db72a48387aaad5f11f14af946dca288' and meter_anchors==meter_doc['source_anchor_sha256'] and all(sha((VERIFICATION/n).read_bytes())==h for n,h in meter_doc['source_sha256'].items())
    receipt['historical_executable_fragments']['meter_schedule']={'scope':'abstract identical entry/live layout and identical sampled interrupt schedule for independently certified windows/multiple pairs; actual planner/native atomic poll/time unproved','receipt_sha256':sha(meter_bytes),'status':'recorded_origin_pass' if meter_ok else 'fail'}
    success=success and meter_ok
    derived_bytes=(VERIFICATION/'wasm_countdown_derived_evidence.json').read_bytes();derived_doc=json.loads(derived_bytes)
    derived_code,derived_log=execute([sys.executable,'-B',str(VERIFICATION/'generate_countdown_loop_invariant.py')],out/'countdown-derived-origin.log',args.case_timeout)
    try:derived_mark=json.loads(derived_log)
    except ValueError:derived_mark={}
    derived_ok=sha(derived_bytes)=='1996b91c0975159d9615498fce6ca0dc4a01bebd2fd013139785f5144c642c52' and all(sha((VERIFICATION/n).read_bytes())==h for n,h in derived_doc['source_sha256'].items()) and all(sha((ROOT/derived_doc[k]['path']).read_bytes())==derived_doc[k]['sha256'] for k in ('fixture_host','older_fixed_emitted_proof')) and derived_code==0 and derived_mark=={'plan':derived_doc['inferred_plan'],'rejections':derived_doc['generator_rejects'],'overlay_sha256':derived_doc['source_sha256']['wasm_countdown_derived.rs']}
    receipt['historical_executable_fragments']['countdown_derived_reference']={'scope':'exact original WAT affine CFG reference invariant/rank and executable reference loop only; no new emitted-body reconstruction, production generator, native or fuel proof','receipt_sha256':sha(derived_bytes),'origin_exit':derived_code,'origin_log_sha256':sha(derived_log.encode()),'status':'recorded_origin_pass' if derived_ok else 'fail'}
    success=success and derived_ok
    batch_bytes=(VERIFICATION/'wasm_countdown_batch_fragment_evidence.json').read_bytes()
    batch_ok=derived_ok and sha(batch_bytes)=='8a3639068bad156e75893ebe8d2d66ed4b1baf55634fecea581cc8ce3ed964e9' and check_recorded_countdown_batch(json.loads(batch_bytes))
    receipt['historical_executable_fragments']['countdown_batch_fragment']={'scope':'recorded historical 247-byte post-successful-tick executable fragment and source-derived invariant, concrete executable assertion mutants; old guest not regenerated nor fresh outer/native/fuel-poll equivalence','receipt_sha256':sha(batch_bytes),'status':'recorded_origin_pass' if batch_ok else 'fail'}
    success=success and batch_ok
    dispatch_bytes=(VERIFICATION/'wasm_countdown_dispatch_frame_evidence.json').read_bytes()
    dispatch_ok=batch_ok and sha(dispatch_bytes)=='05f4104327c4ce17e5fe186a1439c3ec0876cf39cd74b10e1331156d49b02ab0' and check_recorded_countdown_dispatch(json.loads(dispatch_bytes))
    receipt['historical_executable_fragments']['countdown_dispatch_frame']={'scope':'same recorded historical 626-byte body, no-interruption deterministic fuel model full four slots/hi/abstract store, not native polling/time/host or other artifact','receipt_sha256':sha(dispatch_bytes),'status':'recorded_origin_pass' if dispatch_ok else 'fail'}
    success=success and dispatch_ok
    fill_bytes=(VERIFICATION/'wasm_contiguous_fill_evidence.json').read_bytes();fill_doc=json.loads(fill_bytes)
    fill_code,fill_log=execute([sys.executable,'-B',str(VERIFICATION/'check_wasm_contiguous_fill.py')],out/'contiguous-fill-origin.log',args.case_timeout)
    try:fill_mark=ast.literal_eval(fill_log) if len(fill_log)<4096 else {}
    except (ValueError,SyntaxError):fill_mark={}
    fill_ok=sha(fill_bytes)=='0bff5ccaef68fb96e81362f1397661113cb14bff96e1df3c42d8363207839cf5' and all(sha((VERIFICATION/n).read_bytes())==h for n,h in fill_doc['source_sha256'].items()) and sha((ROOT/fill_doc['input']).read_bytes())==fill_doc['decoder_observation']['source'] and fill_code==0 and fill_mark==fill_doc['decoder_observation']
    receipt['historical_executable_fragments']['contiguous_fill_reference']={'scope':'exact WAT14 instruction source-derived independent reference model, bounded prefix and partial trap, no actual emitted/native/fuel or complete wrap','receipt_sha256':sha(fill_bytes),'origin_exit':fill_code,'origin_log_sha256':sha(fill_log.encode()),'status':'recorded_origin_pass' if fill_ok else 'fail'}
    success=success and fill_ok
    wrap_bytes=(VERIFICATION/'wasm_contiguous_fill_wrap_evidence.json').read_bytes();wrap_doc=json.loads(wrap_bytes)
    wrap_ok=fill_ok and sha(wrap_bytes)=='d7655bfc3833e8c614bdb6681e3ac0f6a134f5391980a794050e61c1b2de38b7' and sha(fill_bytes)==wrap_doc['dependency_receipt_sha256'] and fill_mark==wrap_doc['decoder_observation'] and all(sha((VERIFICATION/n).read_bytes())==h for n,h in wrap_doc['source_sha256'].items())
    receipt['historical_executable_fragments']['contiguous_fill_wrap_reference']={'scope':'exact source-anchored independent symbolic memory32 all legal sizes/u32 inputs, wrap and first partial OOB; no actual 4GiB allocation/emitted/native/fuel','receipt_sha256':sha(wrap_bytes),'status':'recorded_origin_pass' if wrap_ok else 'fail'}
    success=success and wrap_ok
    realloc_pos=VERIFICATION/'w03_realloc_slots.rs';realloc_witness=VERIFICATION/'w03_realloc_slots_witness.rs';realloc_neg=VERIFICATION/'w03_realloc_slots_negative.rs'
    if len(expected_negative_functions(realloc_neg,realloc_neg.read_text()))!=3:raise ValueError('historical realloc slice mutation count mismatch')
    source_cuts.extend([(realloc_pos,False,182),(realloc_witness,False,187),(realloc_neg,True,187)])
    contract_bytes=(VERIFICATION/'w03_realloc_contract_evidence.json').read_bytes()
    contract_doc=json.loads(contract_bytes)
    contract_code,contract_log=execute([sys.executable,'-B',str(VERIFICATION/'generate_w03_realloc_contract.py')],out/'w03-realloc-contract-origin.log',args.case_timeout)
    try:contract_mark=json.loads(contract_log)
    except ValueError:contract_mark={}
    contract_ok=realloc_ok and sha(contract_bytes)=='96ce0069008d51f16c3ec2e20d715cd4c61eff779870bfee172bae56af129033' and check_recorded_realloc_contract(contract_doc) and contract_code==0 and contract_mark=={'actual_guest_rechecked':False,'overlay_sha256':contract_doc['derivation']['overlay_sha256'],'plan':contract_doc['derivation']['plan'],'rejected_controls':contract_doc['derivation']['controls']}
    receipt['historical_executable_fragments']['w03_realloc_contract']={'scope':'historical exact WAT11 and emitted slice, generated overlay, proof-source consumer (not source-free); no fresh guest, whole compiler, native or fuel','receipt_sha256':sha(contract_bytes),'origin_log_sha256':sha(contract_log.encode()),'origin_exit':contract_code,'status':'recorded_origin_pass' if contract_ok else 'fail'}
    success=success and contract_ok
    source_cuts.extend([(VERIFICATION/'w03_realloc_contract.rs',False,184),(VERIFICATION/'w03_realloc_contract_consumer.rs',False,186),(VERIFICATION/'w03_realloc_contract_consumer_negative.rs',True,186)])
    if len(expected_negative_functions(SPOOL_NEGATIVE_PATH, SPOOL_NEGATIVE_PATH.read_text())) != 5:
        raise ValueError('abstract spool negative source obligations mismatch')
    source_cuts.extend([(SPOOL_NEGATIVE_PATH.with_name('positive.rs'), False, 11), (SPOOL_NEGATIVE_PATH, True, 11)])
    source_cuts.extend([(VERIFICATION/'spool-range'/'positive.rs', False, 19), (VERIFICATION/'spool-range'/'negative.rs', True, 19)])
    source_cuts.extend([(VERIFICATION/'reachability-math'/'positive.rs', False, 9), (VERIFICATION/'reachability-math'/'negative.rs', True, 9)])
    source_cuts.extend([(VERIFICATION/'stable-filter-math'/'positive.rs', False, 6), (VERIFICATION/'stable-filter-math'/'negative.rs', True, 6)])
    source_cuts.extend([(VERIFICATION/'earliest-error-math'/'positive.rs',False,13),(VERIFICATION/'earliest-error-math'/'negative.rs',True,13)])
    source_cuts.extend([(VERIFICATION/'output-rollback-math'/'positive.rs',False,12),(VERIFICATION/'output-rollback-math'/'negative.rs',True,12)])
    source_cuts.extend([(VERIFICATION/'parent-chain-math'/'positive.rs',False,9),(VERIFICATION/'parent-chain-math'/'negative.rs',True,9)])
    source_cuts.extend([(VERIFICATION/'parent-bucket-math'/'positive.rs',False,33),(VERIFICATION/'parent-bucket-math'/'negative.rs',True,33)])
    source_cuts.extend([(VERIFICATION/'greedy-batch-math'/'positive.rs',False,9),(VERIFICATION/'greedy-batch-math'/'negative.rs',True,9)])
    source_cuts.extend([(VERIFICATION/'minload-math'/'positive.rs',False,14),(VERIFICATION/'minload-math'/'negative.rs',True,14)])
    hot_cold_bytes=(VERIFICATION/'hot-cold-math'/'receipt.json').read_bytes();hot_cold_doc=json.loads(hot_cold_bytes)
    hot_cold_ok=sha(hot_cold_bytes)=='f485d109f81c95aeefeb9520400b4586d75bbb773e21fe962acaa6690de15d3e' and all(sha((VERIFICATION/'hot-cold-math'/n).read_bytes())==x['sha256'] for n,x in hot_cold_doc['files'].items()) and (VERIFICATION/'hot-cold-math'/'lpt.rs').read_bytes()==(VERIFICATION/'minload-math'/'positive.rs').read_bytes() and sha((VERIFICATION/'minload-math'/'receipt.json').read_bytes())==hot_cold_doc['prior_import']['prior_receipt_sha256']
    receipt['historical_executable_fragments']['abstract_hot_cold_import']={'scope':'exact abstract LPT import with fixed classified ordinal/weight premises, no actual Rust machine arithmetic, producer or performance','receipt_sha256':sha(hot_cold_bytes),'status':'recorded_origin_pass' if hot_cold_ok else 'fail'}
    success=success and hot_cold_ok
    source_cuts.extend([(VERIFICATION/'hot-cold-math'/'positive.rs',False,28),(VERIFICATION/'hot-cold-math'/'negative.rs',True,28)])
    load_bytes=(VERIFICATION/'load-bound-math'/'receipt.json').read_bytes();load_doc=json.loads(load_bytes)
    load_ok=sha(load_bytes)=='6c658028293a91b383f988b53b959709f663395c0e90802bd20a659ec8ebee42' and all(sha((VERIFICATION/'load-bound-math'/n).read_bytes())==x['sha256'] for n,x in load_doc['files'].items()) and (VERIFICATION/'load-bound-math'/'lpt.rs').read_bytes()==(VERIFICATION/'minload-math'/'positive.rs').read_bytes()
    receipt['historical_executable_fragments']['abstract_load_import']={'scope':'exact abstract LPT import and sufficient mathematical sum/load/rounding bounds; actual Rust arithmetic/host allocation not established','receipt_sha256':sha(load_bytes),'status':'recorded_origin_pass' if load_ok else 'fail'}
    success=success and load_ok
    source_cuts.extend([(VERIFICATION/'load-bound-math'/'positive.rs',False,31),(VERIFICATION/'load-bound-math'/'negative.rs',True,31)])
    source_cuts.extend([(VERIFICATION/'sort-order-math'/'positive.rs',False,7),(VERIFICATION/'sort-order-math'/'negative.rs',True,7)])
    source_cuts.extend([(VERIFICATION/'emit-events-math'/'positive.rs',False,16),(VERIFICATION/'emit-events-math'/'negative.rs',True,16)])
    source_cuts.extend([(VERIFICATION/'flush-threshold-math'/'positive.rs',False,10),(VERIFICATION/'flush-threshold-math'/'negative.rs',True,10)])
    source_cuts.extend([(VERIFICATION/'staged-collector-math'/'positive.rs',False,12),(VERIFICATION/'staged-collector-math'/'negative.rs',True,12)])
    source_cuts.extend([(VERIFICATION/'versioned-frame-math'/'positive.rs',False,10),(VERIFICATION/'versioned-frame-math'/'negative.rs',True,10)])
    ssa_bytes=(VERIFICATION/'ssa-writeback-math'/'receipt.json').read_bytes();ssa_doc=json.loads(ssa_bytes)
    ssa_ok=sha(ssa_bytes)=='ef75f588ced940f7443ccbf89c3b19850b3030a95990bf414c12ad95033c759f' and all(sha((VERIFICATION/'ssa-writeback-math'/n).read_bytes())==x['sha256'] for n,x in ssa_doc['files'].items()) and (VERIFICATION/'ssa-writeback-math'/'ssa.rs').read_bytes()==(VERIFICATION/'versioned-frame-math'/'positive.rs').read_bytes() and sha((VERIFICATION/'versioned-frame-math'/'receipt.json').read_bytes())==ssa_doc['prior_import']['prior_receipt_sha256']
    receipt['historical_executable_fragments']['abstract_ssa_writeback_import']={'scope':'frozen mathematical versioned frame and writeback schedule only; not actual emitter/scheduler/IO/native/fuel/performance','receipt_sha256':sha(ssa_bytes),'status':'recorded_origin_pass' if ssa_ok else 'fail'}
    success=success and ssa_ok
    source_cuts.extend([(VERIFICATION/'ssa-writeback-math'/'positive.rs',False,18),(VERIFICATION/'ssa-writeback-math'/'negative.rs',True,18)])
    schedule_bytes=(VERIFICATION/'ssa-schedule-math'/'receipt.json').read_bytes();schedule_doc=json.loads(schedule_bytes)
    schedule_ok=sha(schedule_bytes)=='5a1e1f8cdb061fd8829bc6b288fbbcd7d33964bde03a9f51a7d210895bff96cd' and all(sha((VERIFICATION/'ssa-schedule-math'/n).read_bytes())==x['sha256'] for n,x in schedule_doc['files'].items()) and (VERIFICATION/'ssa-schedule-math'/'ssa.rs').read_bytes()==(VERIFICATION/'versioned-frame-math'/'positive.rs').read_bytes() and (VERIFICATION/'ssa-schedule-math'/'wb.rs').read_bytes()==(VERIFICATION/'ssa-writeback-math'/'positive.rs').read_bytes() and sha((VERIFICATION/'versioned-frame-math'/'receipt.json').read_bytes())==schedule_doc['prior_imports']['ssa.rs']['prior_receipt_sha256'] and sha((VERIFICATION/'ssa-writeback-math'/'receipt.json').read_bytes())==schedule_doc['prior_imports']['wb.rs']['prior_receipt_sha256']
    receipt['historical_executable_fragments']['abstract_ssa_schedule_import']={'scope':'canonical ascending touched-slot mathematical bitmap schedule, complete exact prior model imports; no actual emitter/IO/native/performance','receipt_sha256':sha(schedule_bytes),'status':'recorded_origin_pass' if schedule_ok else 'fail'}
    success=success and schedule_ok
    source_cuts.extend([(VERIFICATION/'ssa-schedule-math'/'positive.rs',False,26),(VERIFICATION/'ssa-schedule-math'/'negative.rs',True,26)])
    source_cuts.extend([(VERIFICATION/'live-dag-math'/'positive.rs',False,5),(VERIFICATION/'live-dag-math'/'negative.rs',True,5)])
    closure_bytes=(VERIFICATION/'closure-math'/'receipt.json').read_bytes();closure_doc=json.loads(closure_bytes)
    closure_ok=sha(closure_bytes)=='2db267faf8f33d8d3f51c2850ce151093c19ad0a1fb7bbc376cb4e82d614583a' and all(sha((VERIFICATION/'closure-math'/n).read_bytes())==x['sha256'] for n,x in closure_doc['files'].items()) and (VERIFICATION/'closure-math'/'dag.rs').read_bytes()==(VERIFICATION/'live-dag-math'/'positive.rs').read_bytes() and sha((VERIFICATION/'live-dag-math'/'receipt.json').read_bytes())==closure_doc['prior_import']['receipt_sha256']
    receipt['historical_executable_fragments']['abstract_live_dag_closure_import']={'scope':'exact abstract finite descending dependency and least closure under supplied roots; no actual extractor/emitter/IO/native/fuel/performance','receipt_sha256':sha(closure_bytes),'status':'recorded_origin_pass' if closure_ok else 'fail'}
    success=success and closure_ok
    source_cuts.extend([(VERIFICATION/'closure-math'/'positive.rs',False,12),(VERIFICATION/'closure-math'/'negative.rs',True,12)])
    worklist_bytes=(VERIFICATION/'worklist-dag-math'/'receipt.json').read_bytes();worklist_doc=json.loads(worklist_bytes)
    worklist_ok=sha(worklist_bytes)=='2065d6527b3c885881edc736c5762e5cc375b009b6ca8c25d89f55c2f1e8e8ea' and all(sha((VERIFICATION/'worklist-dag-math'/n).read_bytes())==x['sha256'] for n,x in worklist_doc['files'].items()) and (VERIFICATION/'worklist-dag-math'/'dag.rs').read_bytes()==(VERIFICATION/'live-dag-math'/'positive.rs').read_bytes() and (VERIFICATION/'worklist-dag-math'/'closure.rs').read_bytes()==(VERIFICATION/'closure-math'/'positive.rs').read_bytes() and sha((VERIFICATION/'closure-math'/'receipt.json').read_bytes())==worklist_doc['prior_imports']['closure_receipt_sha256']
    receipt['historical_executable_fragments']['abstract_worklist_dag_import']={'scope':'finite supplied worklist mathematical trace/least closure, not actual Python/runtime/termination/performance','receipt_sha256':sha(worklist_bytes),'status':'recorded_origin_pass' if worklist_ok else 'fail'}
    success=success and worklist_ok
    source_cuts.extend([(VERIFICATION/'worklist-dag-math'/'positive.rs',False,22),(VERIFICATION/'worklist-dag-math'/'negative.rs',True,22)])
    completion_bytes=(VERIFICATION/'bounded-completion-math'/'receipt.json').read_bytes();completion_doc=json.loads(completion_bytes)
    completion_ok=sha(completion_bytes)=='4036c8e4195b1dbd6ac16b27995c8c81d8421c9b9771d5b1e31ce5b50e8698b0' and all(sha((VERIFICATION/'bounded-completion-math'/n).read_bytes())==x['sha256'] for n,x in completion_doc['files'].items()) and (VERIFICATION/'bounded-completion-math'/'dag.rs').read_bytes()==(VERIFICATION/'live-dag-math'/'positive.rs').read_bytes() and (VERIFICATION/'bounded-completion-math'/'closure.rs').read_bytes()==(VERIFICATION/'closure-math'/'positive.rs').read_bytes() and (VERIFICATION/'bounded-completion-math'/'worklist.rs').read_bytes()==(VERIFICATION/'worklist-dag-math'/'positive.rs').read_bytes() and sha((VERIFICATION/'worklist-dag-math'/'receipt.json').read_bytes())==completion_doc['prior_import']['receipt_sha256']
    receipt['historical_executable_fragments']['abstract_bounded_worklist_completion_import']={'scope':'finite abstract worklist completion upper bound only, not actual Python termination or runtime/performance','receipt_sha256':sha(completion_bytes),'status':'recorded_origin_pass' if completion_ok else 'fail'}
    success=success and completion_ok
    source_cuts.extend([(VERIFICATION/'bounded-completion-math'/'positive.rs',False,26),(VERIFICATION/'bounded-completion-math'/'negative.rs',True,26)])
    hosted_math_bytes=(ROOT/'docs/verification-evidence/pure-math-batch-actual-partial.json').read_bytes()
    hosted_math_doc=json.loads(hosted_math_bytes)
    hosted_math_ok=(sha(hosted_math_bytes)=='02a278b58cc257e55a88040a514c45a9f6083d7c084f7f55d456a1ac3049cc93' and hosted_math_doc['conclusion']=='failure' and hosted_math_doc['accepted_individual_cases']==['arena-epoch','spool-descriptor'] and hosted_math_doc['unaccepted_cases']==['resolved-i31','generic-fold','prepaid-fill'] and hosted_math_doc['artifact_metadata']['retrieved'] is False)
    for name,expected_receipt in (
        ('arena-epoch','fcef4019b109876daec3d0eccf3d05be27b47cd44befdd1000703049ae7790ee'),
        ('spool-descriptor','c037917075b44788d848bd27f715163d9ed2d5c40ec4c22f084c9c3c91a015a3'),
    ):
        d=VERIFICATION/(name+'-math');rb=(d/'receipt.json').read_bytes();rd=json.loads(rb)
        pos=HOSTED_PURE_MATH_EXACT[(d/'positive.rs').resolve()];neg=HOSTED_PURE_MATH_EXACT[(d/'negative.rs').resolve()]
        hosted_math_ok=hosted_math_ok and sha(rb)==expected_receipt and rd['status']=='hosted_strict_accepted_individual_math_pair' and rd['central_receipt_sha256']==sha(hosted_math_bytes) and rd['raw_logs_independently_retrieved'] is False and sha((d/'positive.rs').read_bytes())==pos[0] and sha((d/'negative.rs').read_bytes())==neg[0] and [x['verified'] for x in rd['stages']]==[pos[1],neg[1]] and [x['errors'] for x in rd['stages']]==[0,neg[3]] and all(x['accepted'] is True for x in rd['stages'])
    receipt['historical_executable_fragments']['hosted_pure_math_individual_origins']={'scope':'two actual individually strict accepted source-only mathematical pairs; whole hosted batch failed; compact official log and raw digests only, raw independent replay not claimed','receipt_sha256':sha(hosted_math_bytes),'status':'recorded_origin_pass' if hosted_math_ok else 'fail'}
    success=success and hosted_math_ok
    if hosted_math_ok:
        source_cuts.extend([(VERIFICATION/'arena-epoch-math'/'positive.rs',False,10),(VERIFICATION/'arena-epoch-math'/'negative.rs',True,10)])
        source_cuts.extend([(VERIFICATION/'spool-descriptor-math'/'positive.rs',False,13),(VERIFICATION/'spool-descriptor-math'/'negative.rs',True,13)])
    generic_hosted_bytes=(ROOT/'docs/verification-evidence/pure-math-remaining-actual-partial.json').read_bytes()
    generic_hosted_doc=json.loads(generic_hosted_bytes)
    generic_receipt_bytes=(VERIFICATION/'generic_source_first_failure_evidence.json').read_bytes();generic_receipt=json.loads(generic_receipt_bytes)
    generic_pos=VERIFICATION/'generic_source_first_failure.rs';generic_neg=VERIFICATION/'generic_source_first_failure_negative.rs'
    generic_hosted_ok=(sha(generic_hosted_bytes)=='9b30f7296624fa9ca1eb813a77616a86f13af0a3ca29185125a92a161b309f3b' and generic_hosted_doc['conclusion']=='failure' and generic_hosted_doc['accepted_individual_cases']==['generic-fold'] and generic_hosted_doc['unaccepted_cases']==['resolved-i31','prepaid-fill'] and generic_hosted_doc['artifact_metadata']['retrieved'] is False and sha(generic_receipt_bytes)=='1951545037a07bdeb1c218b76d56d70de207068413c158d04957d71a435ac04c' and generic_receipt['central_receipt_sha256']==sha(generic_hosted_bytes) and generic_receipt['raw_logs_independently_retrieved'] is False and sha(generic_pos.read_bytes())=='571b66a78483091bd04550a74ab45475e520eeffea58b47ffc434276dca7aed1' and sha(generic_neg.read_bytes())=='9fd9976c2451fcd57d63c4268945f4d4760e956f6991923ad05c59961668ed74' and [x['verified'] for x in generic_receipt['stages']]==[6,6] and [x['errors'] for x in generic_receipt['stages']]==[0,5] and all(x['accepted'] is True for x in generic_receipt['stages']))
    receipt['historical_executable_fragments']['hosted_generic_first_failure_origin']={'scope':'actual strict individual generic source-only model pair; whole remaining batch failed; compact official log/raw digest, no independent raw replay','receipt_sha256':sha(generic_receipt_bytes),'status':'recorded_origin_pass' if generic_hosted_ok else 'fail'}
    success=success and generic_hosted_ok
    if generic_hosted_ok:source_cuts.extend([(generic_pos,False,6),(generic_neg,True,6)])
    branch_range_hosted_bytes=(ROOT/'docs/verification-evidence/pure-math-optimizer-branch-actual-partial.json').read_bytes()
    branch_range_hosted_doc=json.loads(branch_range_hosted_bytes)
    branch_range_receipt_bytes=(VERIFICATION/'wasm_br_table_range_partition_evidence.json').read_bytes();branch_range_receipt=json.loads(branch_range_receipt_bytes)
    branch_range_pos=VERIFICATION/'wasm_br_table_range_partition.rs';branch_range_neg=VERIFICATION/'wasm_br_table_range_partition_negative.rs'
    branch_range_hosted_ok=(sha(branch_range_hosted_bytes)=='3ebb7c376d8b8f4b292fc7b912fc4947abc3e55cfa0fb67535259ce57568b5f7' and branch_range_hosted_doc['conclusion']=='failure' and branch_range_hosted_doc['accepted_individual_cases']==['br-table-ranges'] and branch_range_hosted_doc['unaccepted_cases']==['optimizer-events'] and branch_range_hosted_doc['artifact_metadata']['retrieved'] is False and sha(branch_range_receipt_bytes)=='5a0490c3fa4fcfc07d6b413f6ea83133796919163bdb2f33c00c9565f38a7fcb' and branch_range_receipt['central_receipt_sha256']==sha(branch_range_hosted_bytes) and branch_range_receipt['raw_logs_independently_retrieved'] is False and sha(branch_range_pos.read_bytes())=='01c4eb2297c8bdd5b2be1a23aa1c4aca9cf5995e0fd08a6e4fece0097a97e00d' and sha(branch_range_neg.read_bytes())=='36ac840b8cf98b122ceaa13e744d839f6f5b2169d382a8b7220e7d5dbc283117' and [x['verified'] for x in branch_range_receipt['stages']]==[7,7] and [x['errors'] for x in branch_range_receipt['stages']]==[0,4] and all(x['accepted'] is True for x in branch_range_receipt['stages']))
    receipt['historical_executable_fragments']['hosted_br_table_range_origin']={'scope':'actual strict individual abstract mathematical branch-range partition; no actual lowering/emitter/native proof; whole batch failed; compact official log/raw digest, no independent raw replay','receipt_sha256':sha(branch_range_receipt_bytes),'status':'recorded_origin_pass' if branch_range_hosted_ok else 'fail'}
    success=success and branch_range_hosted_ok
    if branch_range_hosted_ok:source_cuts.extend([(branch_range_pos,False,7),(branch_range_neg,True,7)])
    for path, is_negative, minimum in source_cuts:
        data = path.read_bytes()
        source = data.decode()
        count = (len(expected_negative_functions(path, source)) if is_negative else
                 sum(name.startswith('incorrect_') for _, name in source_functions(source)))
        source_label = path.parent.name+'-'+path.name if path.parent != VERIFICATION else path.name
        log = out / (Path(source_label).stem + '.log')
        command = [str(args.verus), '--crate-type', 'lib', '--num-threads', '1', '--no-cheating',
                   '--multiple-errors', str(max(10, count)), str(path)]
        code, text = execute(command, log, args.case_timeout)
        record = {'source_sha256': sha(data), 'log_sha256': sha(text.encode()), 'exit': code}
        try:
            record.update(checked_summary(code, text, path, source, is_negative, minimum))
            record['status'] = 'expected_rejection' if is_negative else 'pass'
        except ValueError as error:
            record.update(status='fail', reason=str(error)); success = False
        if path in (historical_pos, historical_neg, debit_pos, debit_neg, span_pos, span_neg):
            record['classification'] = 'historical_exact_executable_fragment_body_mutation' if is_negative else 'historical_exact_executable_fragment_contract'
        receipt['source'][source_label] = record
        write_json(out / 'proof-suite.json', receipt)
    present = {p.name for p in VERIFICATION.glob('verify_*.py')}
    registered = set(ARTIFACTS) | set(ATTACHMENT_ENTRYPOINTS) | DEPENDENT_ARTIFACTS
    if not set(ATTACHMENT_ENTRYPOINTS.values()) <= (set(ARTIFACTS) | DEPENDENT_ARTIFACTS):
        raise ValueError('arbitrary input proof CLI has no registered actual artifact demo')
    if present != registered:
        receipt['artifact_registration_error'] = {'missing': sorted(registered-present),
                                                 'unregistered': sorted(present-registered)}
        success = False
    for script, (case, implementation, _, _) in ARTIFACTS.items():
        target = out / case
        command = [sys.executable, str(VERIFICATION / script), '--verus', str(args.verus)]
        if implementation == 'compiler':
            command += ['--igata-bin', str(args.igata_bin), '--output', str(target)]
        else:
            command += ['--out', str(target)]
        code, text = execute(command, out / (case + '.log'), args.artifact_timeout)
        evidence = target / 'evidence.json'
        ok = code == 0 and evidence.is_file()
        reason = None
        if ok:
            try:
                doc = json.loads(evidence.read_text())
                ok = artifact_version_matches(doc, implementation)
                if not ok:
                    reason = 'artifact receipt missing expected pinned verifier or proof toolchain'
                elif case == 'float-reinterpret':
                    ok = check_float_reinterpret_receipt(doc)
                    if not ok:
                        reason = 'exact independent float source or actual reinterpret controls mismatch'
                elif case == 'typed-float':
                    from verify_typed_float_demo import validate_controls
                    try:
                        validate_controls(json.loads((target/'unsupported-control.json').read_text()),
                                          json.loads((target/'preparation-control.json').read_text()), doc)
                    except (KeyError, ValueError, TypeError, OSError):
                        ok = False
                        reason = 'exact typed float proof/prepare/unsupported control mismatch'
                elif case == 'optimizer-terminal':
                    ok = check_optimizer_terminal_receipt(doc)
                    if not ok:
                        reason = 'exact terminal equal-source match or conditional independent literal rule receipt mismatch'
                elif case == 'optimizer-emit-threshold':
                    ok = check_optimizer_emit_threshold_receipt(doc)
                    if not ok:
                        reason = 'exact emit counter/fallback fragment or projected flush contract receipt mismatch'
                elif case == 'optimizer-resolve':
                    ok = check_optimizer_resolve_receipt(doc)
                    if not ok:
                        reason = 'exact actual reduction resolver projection/negative receipt mismatch'
            except (ValueError, TypeError, AttributeError):
                ok = False
                reason = 'artifact receipt is invalid JSON or schema'
        else:
            reason = 'runner failed or produced no exact receipt'
        record = {'status': 'pass' if ok else 'fail', 'exit': code,
                  'log_sha256': sha(text.encode())}
        if reason:
            record['reason'] = reason
        if evidence.is_file():
            record['evidence_sha256'] = sha(evidence.read_bytes())
        receipt['artifacts'][case] = record
        success &= ok
        write_json(out / 'proof-suite.json', receipt)
    # The reusable proof must import the already verified actual attachment,
    # not an unrelated source fixture or a merely prepared artifact.
    case = 'typed-scalar-sidecar'
    origin = out / 'typed-scalar'
    target = out / case
    sidecar_ok = False
    if receipt['artifacts'].get('typed-scalar', {}).get('status') == 'pass':
        code, log = execute([sys.executable, str(VERIFICATION / 'export_typed_scalar_sidecar.py'),
                             '--artifact', str(origin), '--export-name', 'WideLow',
                             '--igata-bin', str(args.igata_bin), '--verus', str(args.verus),
                             '--output', str(target)], out / (case + '.log'), args.artifact_timeout)
        evidence = target / 'evidence.json'
        if code == 0 and evidence.is_file():
            try:
                doc = json.loads(evidence.read_text())
                sidecar_ok = check_typed_scalar_sidecar_receipt(doc, sha((origin/'evidence.json').read_bytes()))
                sidecar_ok &= sha((target/'sidecar/identity.json').read_bytes()) == doc['pinned_identity_sha256']
            except (ValueError, TypeError, KeyError, OSError):
                sidecar_ok = False
        record = {'status': 'pass' if sidecar_ok else 'fail', 'exit': code,
                  'log_sha256': sha(log.encode())}
        if evidence.is_file():
            record['evidence_sha256'] = sha(evidence.read_bytes())
        if not sidecar_ok:
            record['reason'] = 'exact reusable typed-scalar sidecar receipt or source-free consumer gate failed'
    else:
        record = {'status': 'blocked', 'reason': 'actual typed-scalar attachment did not pass'}
    receipt['artifacts'][case] = record
    success &= sidecar_ok
    write_json(out / 'proof-suite.json', receipt)
    # Preserve a distinct strengthened failure-fuel/progress proof on the
    # already verified arbitrary-named countdown's exact emitted body.
    case = 'countdown-failure'
    origin = out / 'typed-control'
    target = out / case
    failure_ok = False
    if receipt['artifacts'].get('typed-control', {}).get('status') == 'pass':
        code, log = execute([sys.executable, str(VERIFICATION / 'verify_countdown_failure.py'),
                             '--artifact', str(origin), '--export-name', 'RepeatUntilZero',
                             '--verus', str(args.verus), '--output', str(target)],
                            out / (case + '.log'), args.artifact_timeout)
        evidence = target / 'evidence.json'
        if code == 0 and evidence.is_file():
            try:
                failure_ok = check_countdown_failure_receipt(json.loads(evidence.read_text()),
                                                             json.loads((origin/'evidence.json').read_text()))
            except (ValueError, OSError, TypeError):
                failure_ok = False
        record = {'status': 'pass' if failure_ok else 'fail', 'exit': code,
                  'log_sha256': sha(log.encode())}
        if evidence.is_file():
            record['evidence_sha256'] = sha(evidence.read_bytes())
        if not failure_ok:
            record['reason'] = 'exact strengthened countdown failure/progress receipt failed'
    else:
        record = {'status': 'blocked', 'reason': 'actual typed-control attachment did not pass'}
    receipt['artifacts'][case] = record
    success &= failure_ok
    write_json(out / 'proof-suite.json', receipt)
    # Strengthen the prior actual countdown failure proof with all raw slots.
    case = 'countdown-failure-frame'
    predecessor = out / 'countdown-failure'
    target = out / case
    frame_ok = False
    if failure_ok:
        code, log = execute([sys.executable, str(VERIFICATION / 'verify_countdown_failure_frame.py'),
                             '--artifact', str(origin), '--failure-proof', str(predecessor),
                             '--export-name', 'RepeatUntilZero', '--verus', str(args.verus),
                             '--output', str(target)], out / (case + '.log'), args.artifact_timeout)
        evidence = target / 'evidence.json'
        if code == 0 and evidence.is_file():
            try:
                frame_ok = check_countdown_failure_frame_receipt(
                    json.loads(evidence.read_text()),
                    json.loads((origin/'evidence.json').read_text()),
                    json.loads((predecessor/'evidence.json').read_text()))
            except (ValueError, OSError, TypeError):
                frame_ok = False
        record = {'status': 'pass' if frame_ok else 'fail', 'exit': code,
                  'log_sha256': sha(log.encode())}
        if evidence.is_file():
            record['evidence_sha256'] = sha(evidence.read_bytes())
        if not frame_ok:
            record['reason'] = 'exact strengthened countdown raw-frame receipt failed'
    else:
        record = {'status': 'blocked', 'reason': 'prior exact failure/progress proof did not pass'}
    receipt['artifacts'][case] = record
    success &= frame_ok
    write_json(out / 'proof-suite.json', receipt)
    case = 'typed-store'
    origin = out/'typed-control'
    target = out/case
    store_ok = False
    if receipt['artifacts'].get('typed-control',{}).get('status') == 'pass':
        code, log = execute([sys.executable, str(VERIFICATION/'verify_typed_store_demo.py'),
                             '--source-proof',str(origin),'--igata-bin',str(args.igata_bin),
                             '--verus',str(args.verus),'--output',str(target)],
                            out/(case+'.log'),args.artifact_timeout)
        store_receipts = {}
        record = {'status':'fail','exit':code,'log_sha256':sha(log.encode())}
        if code == 0:
            try:
                parent_path = origin/'evidence.json'
                parent = json.loads(parent_path.read_text())
                store_ok = True
                for kind in ('memory','global'):
                    path = target/kind/'evidence.json'
                    verified = json.loads(path.read_text())
                    prepared = json.loads((target/kind/'preparation-control.json').read_text())
                    unsupported = json.loads((target/kind/'unsupported-control.json').read_text())
                    ok = (check_typed_store_receipt(verified,parent,sha(parent_path.read_bytes()),kind)
                          and unsupported['status'] == 'unsupported_input'
                          and not unsupported['compiler_invoked'] and not unsupported['solver_invoked']
                          and prepared['status'] == 'prepared_not_verified'
                          and all(prepared[k] == verified[k] for k in
                                  ('input_sha256','decoded_sha256','functions','ordinary_generated_hashes','binding_negative_controls')))
                    store_receipts[kind] = {'passed':ok,'evidence_sha256':sha(path.read_bytes())}
                    store_ok &= ok
            except (OSError,ValueError,TypeError,KeyError):
                store_ok = False
        record['modules'] = store_receipts
        record['status'] = 'pass' if store_ok else 'fail'
        if not store_ok:
            record['reason'] = 'actual stateful proof, source export, binding or control receipt mismatch'
    else:
        record = {'status':'blocked','reason':'verified typed-control source export missing'}
    receipt['artifacts'][case] = record
    success &= store_ok
    write_json(out/'proof-suite.json',receipt)
    case = 'i32-extra'
    origin = out/'typed-control'
    target = out/case
    extra_ok = False
    if receipt['artifacts'].get('typed-control',{}).get('status') == 'pass':
        code, log = execute([sys.executable,str(VERIFICATION/'verify_i32_extra.py'),
                             '--source-proof',str(origin),'--igata-bin',str(args.igata_bin),
                             '--verus',str(args.verus),'--output',str(target)],
                            out/(case+'.log'),args.artifact_timeout)
        path = target/'evidence.json'
        record = {'status':'fail','exit':code,'log_sha256':sha(log.encode())}
        if code == 0 and path.is_file():
            try:
                parent = origin/'evidence.json'
                extra_ok = check_i32_extra_receipt(json.loads(path.read_text()),json.loads(parent.read_text()),sha(parent.read_bytes()))
            except (OSError,TypeError,ValueError):
                extra_ok = False
            record['evidence_sha256'] = sha(path.read_bytes())
        record['status'] = 'pass' if extra_ok else 'fail'
        if not extra_ok:
            record['reason'] = 'exact additional i32 artifact or reused-source/negative receipt mismatch'
    else:
        record = {'status':'blocked','reason':'typed-control source proof missing'}
    receipt['artifacts'][case] = record
    success &= extra_ok
    write_json(out/'proof-suite.json',receipt)
    case = 'bitcounts'
    origin = out/'typed-control'
    target = out/case
    bitcount_ok = False
    if receipt['artifacts'].get('typed-control',{}).get('status') == 'pass':
        code, log = execute([sys.executable,str(VERIFICATION/'verify_bitcounts.py'),
                             '--source-proof',str(origin),'--igata-bin',str(args.igata_bin),
                             '--verus',str(args.verus),'--output',str(target)],
                            out/(case+'.log'),args.artifact_timeout)
        path = target/'evidence.json'
        record = {'status':'fail','exit':code,'log_sha256':sha(log.encode())}
        if code == 0 and path.is_file():
            try:
                parent = origin/'evidence.json'
                bitcount_ok = check_bitcount_receipt(json.loads(path.read_text()),json.loads(parent.read_text()),sha(parent.read_bytes()))
            except (OSError,TypeError,ValueError,KeyError):
                bitcount_ok = False
            record['evidence_sha256'] = sha(path.read_bytes())
        record['status'] = 'pass' if bitcount_ok else 'fail'
        if not bitcount_ok:
            record['reason'] = 'exact six bitcount actual dispatcher/reused-source/negative receipt mismatch'
    else:
        record = {'status':'blocked','reason':'typed-control source proof missing'}
    receipt['artifacts'][case] = record
    success &= bitcount_ok
    write_json(out/'proof-suite.json',receipt)
    case = 'typed-bitcount'
    origin = out/'typed-control'
    target = out/case
    typed_ok = False
    if receipt['artifacts'].get('typed-control',{}).get('status') == 'pass':
        code, log = execute([sys.executable,str(VERIFICATION/'verify_typed_bitcount_demo.py'),
                             '--source-proof',str(origin),'--igata-bin',str(args.igata_bin),
                             '--verus',str(args.verus),'--output',str(target)],
                            out/(case+'.log'),args.artifact_timeout)
        path = target/'evidence.json'
        record = {'status':'fail','exit':code,'log_sha256':sha(log.encode())}
        if code == 0 and path.is_file():
            try:
                from verify_typed_bitcount_demo import validate_controls
                parent_path = origin/'evidence.json'
                parent = json.loads(parent_path.read_text())
                doc = json.loads(path.read_text())
                validate_controls(json.loads((target/'unsupported-control.json').read_text()),
                                  json.loads((target/'preparation-control.json').read_text()), doc)
                typed_ok = (artifact_version_matches(doc,'compiler')
                            and artifact_version_matches(parent,'compiler')
                            and parent['status']=='verified_named_typed_control_artifact'
                            and doc['reused_source_receipt_sha256']==sha(parent_path.read_bytes())
                            and all(doc[k]==parent[k] for k in ('compiler_sha256','source_export',
                                'source_artifacts','independent_semantics_sha256'))
                            and doc['bridge_helper_sha256']==sha((VERIFICATION/'bitcount_bridge.rs.in').read_bytes())
                            and doc['independent_semantics_sha256']==sha((VERIFICATION/'wasm_semantics.rs').read_bytes()))
            except (OSError,TypeError,ValueError,KeyError,IndexError,AttributeError):
                typed_ok = False
            record['evidence_sha256'] = sha(path.read_bytes())
        record['status'] = 'pass' if typed_ok else 'fail'
        if not typed_ok:
            record['reason'] = 'named bitcount proof, exact source/binding/prepare/unsupported control mismatch'
    else:
        record = {'status':'blocked','reason':'typed-control source proof missing'}
    receipt['artifacts'][case] = record
    success &= typed_ok
    write_json(out/'proof-suite.json',receipt)
    case = 'typed-bitcount-sidecar'
    origin = out/'typed-bitcount'
    target = out/case
    sidecar_ok = False
    if receipt['artifacts'].get('typed-bitcount',{}).get('status') == 'pass':
        code,log = execute([sys.executable,str(VERIFICATION/'export_typed_bitcount_sidecar.py'),
                            '--artifact',str(origin),'--source-proof',str(out/'typed-control'),
                            '--export-name','HighZerosAlias','--igata-bin',str(args.igata_bin),
                            '--verus',str(args.verus),'--output',str(target)],out/(case+'.log'),args.artifact_timeout)
        path=target/'evidence.json'
        record={'status':'fail','exit':code,'log_sha256':sha(log.encode())}
        if code==0 and path.is_file():
            try:
                doc=json.loads(path.read_text()); parent_path=origin/'evidence.json'
                sidecar_ok=check_typed_bitcount_sidecar_receipt(doc,json.loads(parent_path.read_text()),sha(parent_path.read_bytes()))
                sidecar_ok &= sha((target/'sidecar/identity.json').read_bytes())==doc['identity_sha256']
                sidecar_ok &= all(sha((target/'sidecar'/name).read_bytes())==digest for name,digest in doc['identity']['proof_artifacts'].items())
            except (OSError,ValueError,TypeError,KeyError,AttributeError):
                sidecar_ok=False
            record['evidence_sha256']=sha(path.read_bytes())
        record['status']='pass' if sidecar_ok else 'fail'
        if not sidecar_ok:record['reason']='exact named bitcount sidecar producer/reproof/consumer identity gate failed'
    else:
        record={'status':'blocked','reason':'named bitcount attachment did not pass'}
    receipt['artifacts'][case]=record
    success &= sidecar_ok
    write_json(out/'proof-suite.json',receipt)
    case='typed-store-sidecar'
    origin=out/'typed-store'
    target=out/case
    sidecar_ok=False
    if (receipt['artifacts'].get('typed-store',{}).get('status')=='pass'
            and receipt['artifacts'].get('typed-control',{}).get('status')=='pass'):
        code, log=execute([sys.executable,str(VERIFICATION/'verify_typed_store_sidecar_demo.py'),
                           '--artifact',str(origin),'--source-proof',str(out/'typed-control'),
                           '--igata-bin',str(args.igata_bin),'--verus',str(args.verus),'--output',str(target)],
                          out/(case+'.log'),args.artifact_timeout)
        path=target/'evidence.json'
        record={'status':'fail','exit':code,'log_sha256':sha(log.encode())}
        if code==0 and path.is_file():
            try:
                from verify_typed_store_sidecar_demo import validate
                demo=json.loads(path.read_text())
                sidecar_ok=(demo['status']=='verified_named_stateful_sidecar_demo'
                            and set(demo['modules'])=={'memory','global'})
                for kind in ('memory','global'):
                    evidence=target/kind/'evidence.json'
                    doc=json.loads(evidence.read_text())
                    parent_path=origin/kind/'evidence.json'
                    sidecar_ok &= (validate(doc,json.loads(parent_path.read_text()),sha(parent_path.read_bytes()))
                                  and artifact_version_matches(doc['consumer'],'compiler')
                                  and demo['modules'][kind]=={'status':'pass','evidence_sha256':sha(evidence.read_bytes()),'identity_sha256':doc['identity_sha256']}
                                  and sha((target/kind/'sidecar/identity.json').read_bytes())==doc['identity_sha256']
                                  and all(sha((target/kind/'sidecar'/n).read_bytes())==h for n,h in doc['identity']['proof_artifacts'].items()))
            except (OSError,ValueError,TypeError,KeyError,AttributeError,StopIteration):
                sidecar_ok=False
            record['evidence_sha256']=sha(path.read_bytes())
        record['status']='pass' if sidecar_ok else 'fail'
        if not sidecar_ok:record['reason']='exact stateful sidecar producer/consumer/negative gate failed'
    else:
        record={'status':'blocked','reason':'actual typed-store or verified typed-control source missing'}
    receipt['artifacts'][case]=record
    success &= sidecar_ok
    write_json(out/'proof-suite.json',receipt)
    # Dependent named division proof and source-free sidecar use the verified
    # typed-control source export, never an unrelated or prepared artifact.
    for case,origin_case,script,extras in (
        ('typed-division','typed-control','verify_typed_division_demo.py',[]),
        ('typed-division-sidecar','typed-division','export_typed_division_sidecar.py',['--artifact',str(out/'typed-division'),'--export-name','SignedWide']),
    ):
        origin=out/origin_case;target=out/case;ok=False
        if (receipt['artifacts'].get(origin_case,{}).get('status')=='pass'
                and receipt['artifacts'].get('typed-control',{}).get('status')=='pass'):
            code,log=execute([sys.executable,str(VERIFICATION/script),
                              '--source-proof',str(out/'typed-control'),'--igata-bin',str(args.igata_bin),
                              '--verus',str(args.verus),'--output',str(target),*extras],
                             out/(case+'.log'),args.artifact_timeout)
            path=target/'evidence.json';record={'status':'fail','exit':code,'log_sha256':sha(log.encode())}
            if code==0 and path.is_file():
                try:
                    doc=json.loads(path.read_text());parent_path=origin/'evidence.json'
                    parent=json.loads(parent_path.read_text());parent_sha=sha(parent_path.read_bytes())
                    if case=='typed-division':
                        from verify_typed_division_demo import validate
                        ok=(validate(json.loads((target/'preparation-control.json').read_text()),doc,
                                     json.loads((target/'unsupported-control.json').read_text()))
                            and check_typed_division_receipt(doc,parent,parent_sha))
                    else:
                        ok=(check_typed_division_sidecar_receipt(doc,parent,parent_sha)
                            and sha((target/'sidecar/identity.json').read_bytes())==doc['identity_sha256']
                            and all(sha((target/'sidecar'/n).read_bytes())==h for n,h in doc['identity']['proof_artifacts'].items()))
                except (OSError,ValueError,TypeError,KeyError,AttributeError,RuntimeError,StopIteration):
                    ok=False
                record['evidence_sha256']=sha(path.read_bytes())
            record['status']='pass' if ok else 'fail'
            if not ok:record['reason']='exact named division or source-free signed division receipt/identity gate failed'
        else:
            record={'status':'blocked','reason':'verified parent/source proof missing'}
        receipt['artifacts'][case]=record
        success &= ok
        write_json(out/'proof-suite.json',receipt)
    # Upstream TLA verification is a real, distinct solver run. It is not
    # an Igata protocol proof. New application scripts need explicit wiring.
    tla_scripts = {path.name for path in (VERIFICATION / 'tla').glob('*.py')}
    if tla_scripts != {'prepare.py', 'verify_worker.py', 'verify_worker_reply.py', 'verify_wait_protocol.py', 'verify_wait_notify_rank.py'}:
        receipt['temporal_registration_error'] = {'scripts': sorted(tla_scripts)}
        success = False
    tla = out / 'tla-upstream'
    code, text = execute([sys.executable, str(VERIFICATION / 'tla/prepare.py'),
                          '--verus', str(args.verus), '--output', str(tla)],
                         out / 'tla-upstream.log', args.artifact_timeout)
    evidence = tla / 'upstream_evidence.json'
    ok = False
    upstream_reason = 'upstream runner failed or produced no receipt'
    if code == 0 and evidence.is_file():
        try:
            doc = json.loads(evidence.read_text())
            tracked = json.loads((VERIFICATION / 'tla/upstream_initial_evidence.json').read_text())
            ok = (doc.get('sources') == tracked.get('sources')
                  and doc.get('status') == 'verified_upstream_library_only'
                  and doc.get('verified') == 145 and doc.get('errors') == 0
                  and f'Version: {VERSION}' in doc.get('verifier_version', ''))
            upstream_reason = 'upstream source, obligation count, status or toolchain differs'
        except (ValueError, TypeError, AttributeError):
            ok = False
            upstream_reason = 'invalid upstream receipt schema'
    receipt['temporal_upstream'] = {'status': 'pass' if ok else 'fail', 'exit': code,
                                    'log_sha256': sha(text.encode()),
                                    'scope': 'upstream library only, not Igata protocol proof'}
    if not ok:
        receipt['temporal_upstream']['reason'] = upstream_reason
    if evidence.is_file():
        receipt['temporal_upstream']['evidence_sha256'] = sha(evidence.read_bytes())
    success &= ok
    write_json(out / 'proof-suite.json', receipt)
    # Execute the actual-mapped abstract worker protocol independently of
    # compiler artifacts. Reuse the verified upstream tree without changing
    # its pin. If upstream verification failed, the worker is blocked.
    worker = out / 'tla-worker'
    if ok:
        code, text = execute([sys.executable, str(VERIFICATION / 'tla/verify_worker.py'),
                              '--verus', str(args.verus), '--upstream-source', str(tla),
                              '--out', str(worker)], out / 'tla-worker.log', args.artifact_timeout)
        worker_evidence = worker / 'worker_evidence.json'
        worker_ok = False
        worker_reason = 'worker runner failed or produced no receipt'
        if code == 0 and worker_evidence.is_file():
            try:
                doc = json.loads(worker_evidence.read_text())
                tracked, matched_receipt = matching_temporal_receipt('worker', doc)
                pos, neg = doc['cases']['positive'], doc['cases']['negative']
                worker_ok = (doc.get('status') == 'verified_abstract_worker_protocol'
                    and pos['exit'] == 0 and pos['errors'] == 0 and neg['exit'] == 1 and neg['errors'] > 0)
                worker_reason = 'worker proof outcome differs from admitted positive or negatives'
            except ValueError:
                worker_ok = False
                worker_reason = 'invalid or unmatched exact worker receipt'
            except (TypeError, AttributeError, KeyError):
                worker_ok = False
                worker_reason = 'invalid worker receipt schema'
        receipt['temporal_worker'] = {'status': 'pass' if worker_ok else 'fail', 'exit': code,
                                      'log_sha256': sha(text.encode()),
                                      'scope': 'abstract one-pending worker protocol, not native refinement'}
        if worker_evidence.is_file():
            receipt['temporal_worker']['evidence_sha256'] = sha(worker_evidence.read_bytes())
        if worker_ok:
            receipt['temporal_worker']['matched_receipt'] = matched_receipt
        else:
            receipt['temporal_worker']['reason'] = worker_reason
        success &= worker_ok
    else:
        receipt['temporal_worker'] = {'status': 'blocked', 'reason': 'upstream library proof not established'}
        success = False
    # The Reply fragments are another independent actual-mapped cut.
    # Verify even if worker receipt comparison failed, when upstream passed.
    reply = out / 'tla-worker-reply'
    if ok:
        code, text = execute([sys.executable, str(VERIFICATION / 'tla/verify_worker_reply.py'),
                              '--verus', str(args.verus), '--upstream-source', str(tla),
                              '--out', str(reply)], out / 'tla-worker-reply.log', args.artifact_timeout)
        reply_evidence = reply / 'worker_reply_evidence.json'
        reply_ok = False
        reply_reason = 'reply runner failed or produced no receipt'
        if code == 0 and reply_evidence.is_file():
            try:
                doc = json.loads(reply_evidence.read_text())
                tracked, reply_receipt = matching_temporal_receipt('worker_reply', doc)
                cases = doc['cases']
                reply_ok = (doc.get('status') == 'verified_projected_reply_fragments'
                    and cases['positive']['exit'] == 0 and cases['positive']['errors'] == 0
                    and all(cases[k]['exit'] == 1 and cases[k]['errors'] == 1
                            for k in ('wrong_publication', 'wrong_capture', 'wrong_consume')))
                reply_reason = 'reply proof outcome differs from admitted positive or negatives'
            except ValueError:
                reply_ok = False
                reply_reason = 'invalid or unmatched exact reply receipt'
            except (TypeError, AttributeError, KeyError):
                reply_ok = False
                reply_reason = 'invalid reply receipt schema'
        receipt['temporal_worker_reply'] = {'status': 'pass' if reply_ok else 'fail', 'exit': code,
                                            'log_sha256': sha(text.encode()),
                                            'scope': 'projected executable reply fragments, not native lock/waker proof'}
        if reply_evidence.is_file():
            receipt['temporal_worker_reply']['evidence_sha256'] = sha(reply_evidence.read_bytes())
        if reply_ok:
            receipt['temporal_worker_reply']['matched_receipt'] = reply_receipt
        else:
            receipt['temporal_worker_reply']['reason'] = reply_reason
        success &= reply_ok
    else:
        receipt['temporal_worker_reply'] = {'status': 'blocked', 'reason': 'upstream library proof not established'}
        success = False
    # Independent wait/notify temporal projection with the same upstream
    # library and historical exact Loom method pin; not native scheduling.
    wait = out / 'tla-wait'
    if ok:
        code, text = execute([sys.executable, str(VERIFICATION / 'tla/verify_wait_protocol.py'),
                              '--verus', str(args.verus), '--upstream-source', str(tla),
                              '--out', str(wait)], out / 'tla-wait.log', args.artifact_timeout)
        wait_evidence = wait / 'wait_protocol_evidence.json'
        wait_ok = False
        wait_reason = 'wait runner failed or produced no receipt'
        if code == 0 and wait_evidence.is_file():
            try:
                doc = json.loads(wait_evidence.read_text())
                tracked, wait_receipt = matching_temporal_receipt('wait_protocol', doc)
                cases = doc['cases']
                wait_ok = (doc.get('status') == 'verified_abstract_wait_protocol'
                    and doc.get('upstream_verified') == 145 and doc.get('igata_model_verified') == 18
                    and cases['positive']['exit'] == 0 and cases['positive']['verified'] == 163 and cases['positive']['errors'] == 0
                    and cases['negative']['exit'] == 1 and cases['negative']['verified'] == 163 and cases['negative']['errors'] == 10
                    and cases['temporal_negative']['exit'] == 1 and cases['temporal_negative']['verified'] == 163 and cases['temporal_negative']['errors'] == 3)
                wait_reason = 'wait proof outcome differs from admitted obligations'
            except (ValueError, TypeError, AttributeError, KeyError):
                wait_ok = False
                wait_reason = 'invalid or unmatched exact wait receipt'
        receipt['temporal_wait'] = {'status': 'pass' if wait_ok else 'fail', 'exit': code,
                                    'log_sha256': sha(text.encode()),
                                    'scope': 'distinguished waiter abstract projection, not native memory or scheduling proof'}
        if wait_evidence.is_file():
            receipt['temporal_wait']['evidence_sha256'] = sha(wait_evidence.read_bytes())
        if wait_ok:
            receipt['temporal_wait']['matched_receipt'] = wait_receipt
        else:
            receipt['temporal_wait']['reason'] = wait_reason
        success &= wait_ok
    else:
        receipt['temporal_wait'] = {'status': 'blocked', 'reason': 'upstream library proof not established'}
        success = False
    # Dedicated fresh conditional rank proof over the already-prepared library.
    # The historical receipt is an identity check, never a live replay substitute.
    rank = out/'tla-wait-rank'
    if receipt['temporal_wait']['status']=='pass':
        rank_runner=VERIFICATION/'tla'/'verify_wait_notify_rank.py'
        rank_ok=False;rank_reason='fresh rank runner failed or produced no exact receipt'
        if sha(rank_runner.read_bytes())!='acb3ef8ccee1bd3068b1b8ce7f01d94f3fbd0b633f8783150ecd044fa88324f5':
            code=None;text='rank runner source pin changed'
        else:
            code,text=execute([sys.executable,'-B',str(rank_runner),'--upstream-source',str(tla),'--verus',str(args.verus),'--out',str(rank),'--timeout','90'],out/'tla-wait-rank.log',args.artifact_timeout)
        rank_evidence=rank/'rank-evidence.json'
        if code==0 and rank_evidence.is_file():
            try:
                doc=json.loads(rank_evidence.read_text());stages=doc['stages']
                historic=VERIFICATION/'tla'/'wait_notify_rank_evidence.json'
                expected=json.loads(historic.read_text())['strict_negative_postconditions']
                named=[[x['line'],x['function']] for x in expected]
                rank_ok=(doc['status']=='verified_conditional_queued_waiter_liveness_fresh'
                         and doc['upstream_commit']=='ff97d67bd2dd1e3f277dbf182d4c907aa7b0eee8'
                         and doc['historical_receipt_sha256']==sha(historic.read_bytes())=='1431d9ebe68f0a97db964d2aa428a2d6209bb92828ca16f7979b59aaeec34703'
                         and set(stages)=={'positive','negative'}
                         and stages['positive']['accepted'] is True and stages['negative']['accepted'] is True
                         and [stages['positive'][k] for k in ('exit','verified','errors')]==[0,169,0]
                         and [stages['negative'][k] for k in ('exit','verified','errors')]==[1,169,5]
                         and stages['positive']['intended']==[] and stages['negative']['intended']==named
                         and all((rank/(k+'.log')).is_file() and sha((rank/(k+'.log')).read_bytes())==stages[k]['raw_sha256'] and (rank/(k+'.log')).stat().st_size==stages[k]['raw_bytes'] for k in stages))
                rank_reason='fresh rank outcome differs from exact admitted source obligations'
            except (OSError,ValueError,KeyError,TypeError,AttributeError):
                rank_ok=False;rank_reason='invalid fresh rank evidence'
        receipt['temporal_wait_rank']={'status':'pass' if rank_ok else 'fail','exit':code,'log_sha256':sha(text.encode()),'scope':'conditional useful same-address service/rank plus ready poll fairness; not native occurrence, OS/clock or unconditional Woken'}
        if rank_evidence.is_file():receipt['temporal_wait_rank']['evidence_sha256']=sha(rank_evidence.read_bytes())
        if not rank_ok:receipt['temporal_wait_rank']['reason']=rank_reason
        success &= rank_ok
    else:
        receipt['temporal_wait_rank']={'status':'blocked','reason':'base wait proof not established'}
        success=False
    receipt['registered_suite_passed'] = success
    write_json(out / 'proof-suite.json', receipt)
    emit_aggregate_summary(receipt, 'proof', out / 'proof-suite.json', source_cuts)
    for scope in ('source', 'artifacts'):
        for name, result in receipt[scope].items():
            if result.get('status') == 'fail':
                print(f"{scope}/{name}: {result.get('reason', 'receipt did not pass')}", flush=True)
    for name in ('temporal_upstream', 'temporal_worker', 'temporal_worker_reply', 'temporal_wait', 'temporal_wait_rank'):
        if receipt[name]['status'] != 'pass':
            print(f"{name}: {receipt[name]['status']}: {receipt[name].get('reason', 'check case log and receipt')}", flush=True)
    if 'artifact_registration_error' in receipt or 'temporal_registration_error' in receipt:
        print('Unregistered or missing proof runner(s); see proof-suite.json', flush=True)
    return 0 if success else 1


def ordinary_suite(args: argparse.Namespace) -> int:
    out = args.output.resolve()
    previous = json.loads((out / 'proof-suite.json').read_text())
    receipt = {'scope': 'ordinary Cargo consumer of exact positive emitted artifacts; no new formal proof',
               'cargo_version': subprocess.check_output(['cargo', '--version'], text=True).strip(),
               'proof_suite_sha256': sha((out / 'proof-suite.json').read_bytes()), 'cases': {}}
    success = True
    for _, (case, _, consumer, flags) in ARTIFACTS.items():
        if consumer is None:
            # A proof of an actual compiler predicate does not create a
            # generated runtime artifact. It has no ordinary guest consumer.
            receipt['cases'][case] = {'status': 'not_applicable', 'reason': 'compiler predicate, no emitted guest'}
            continue
        if previous['artifacts'].get(case, {}).get('status') != 'pass':
            receipt['cases'][case] = {'status': 'blocked', 'reason': 'no successful artifact proof receipt'}
            success = False
        else:
            directory = out / case
            code, text = execute([sys.executable, str(VERIFICATION / consumer), str(directory), *flags],
                                 out / (case + '.ordinary.log'), args.artifact_timeout)
            evidence = directory / 'ordinary-evidence.json'
            ok = code == 0 and evidence.is_file()
            if ok and case == 'float-reinterpret':
                try:
                    doc = json.loads(evidence.read_text())
                    proof = json.loads((directory/'evidence.json').read_text())
                    ok = (doc['exit']==0 and doc['total_cases']==864
                          and doc['cases']=={name:216 for name in proof['operators']}
                          and doc['ordinary_tree_packages']==['float-reinterpret-consumer','igata-guest']
                          and doc['ordinary_generated_hashes']==proof['ordinary_generated_hashes']
                          and doc['raw_and_typed_native_apis'] is True and doc['nan_payload_and_signed_zero'] is True)
                except (ValueError,TypeError,KeyError,OSError):
                    ok=False
            if ok and case == 'typed-float':
                try:
                    doc = json.loads(evidence.read_text())
                    proof = json.loads((directory/'evidence.json').read_text())
                    ok = (doc['exit']==0 and doc['total_cases']==1080
                          and doc['cases']=={f['export']:216 for f in proof['functions']}
                          and doc['ordinary_tree_packages']==['typed-float-consumer','igata-guest']
                          and doc['ordinary_generated_hashes']==proof['ordinary_generated_hashes']
                          and doc['input_sha256']==proof['input_sha256'] and doc['decoded_sha256']==proof['decoded_sha256']
                          and doc['raw_and_typed_native_apis'] is True)
                except (ValueError,TypeError,KeyError,OSError):
                    ok=False
            receipt['cases'][case] = {'status': 'pass' if ok else 'fail', 'exit': code,
                                     'log_sha256': sha(text.encode())}
            if evidence.is_file():
                receipt['cases'][case]['evidence_sha256'] = sha(evidence.read_bytes())
            success &= ok
        write_json(out / 'ordinary-suite.json', receipt)
    case = 'typed-scalar-sidecar'
    if previous['artifacts'].get(case, {}).get('status') != 'pass':
        receipt['cases'][case] = {'status': 'blocked', 'reason': 'no successful reusable artifact proof receipt'}
        success = False
    else:
        directory = out / case
        code, log = execute([sys.executable, str(VERIFICATION / 'check_ordinary_typed_scalar_sidecar.py'),
                             str(out / 'typed-scalar'), str(directory)],
                            out / (case + '.ordinary.log'), args.artifact_timeout)
        evidence = directory / 'ordinary-evidence.json'
        ok = False
        if code == 0 and evidence.is_file():
            try:
                doc = json.loads(evidence.read_text())
                proof = json.loads((directory/'evidence.json').read_text())
                ok = (doc['exit'] == 0 and doc['cases'] == 32 and doc['calls'] == 64
                      and doc['ordinary_tree_packages'] == ['typed-scalar-reuse-consumer', 'igata-guest']
                      and doc['pinned_identity_sha256'] == proof['pinned_identity_sha256']
                      and doc['selected_function'] == proof['identity']['function'])
            except (ValueError, KeyError, TypeError):
                ok = False
        record = {'status': 'pass' if ok else 'fail', 'exit': code,
                  'log_sha256': sha(log.encode())}
        if evidence.is_file():
            record['evidence_sha256'] = sha(evidence.read_bytes())
        receipt['cases'][case] = record
        success &= ok
    # The strengthened countdown proof erases to the exact same generated
    # module as typed-control. Link the already executed ordinary consumer
    # instead of double-counting or rebuilding the same ordinary cases.
    for case in ('countdown-failure', 'countdown-failure-frame'):
        same_ok = False
        if (previous['artifacts'].get(case, {}).get('status') == 'pass'
                and receipt['cases'].get('typed-control', {}).get('status') == 'pass'):
            try:
                source = out/'typed-control'/'ordinary-evidence.json'
                ordinary = json.loads(source.read_text())
                proof = json.loads((out/case/'evidence.json').read_text())
                same_ok = (ordinary['exit'] == 0 and ordinary['total_cases'] == 328
                           and ordinary['ordinary_generated_hashes'] == proof['ordinary_generated_hashes'])
                if same_ok:
                    receipt['cases'][case] = {'status': 'pass', 'scope':'same actual typed-control artifact; no new ordinary cases counted',
                                              'evidence_sha256':sha(source.read_bytes())}
            except (ValueError, KeyError, TypeError, OSError):
                same_ok = False
        if not same_ok:
            receipt['cases'][case] = {'status':'blocked','reason':'exact shared typed-control ordinary artifact evidence missing or mismatched'}
        success &= same_ok
    for kind, expected in [('memory',768),('global',72)]:
        case = 'typed-store-'+kind
        path = out/'typed-store'/kind
        ok = False
        if previous['artifacts'].get('typed-store',{}).get('status') == 'pass':
            code, log = execute([sys.executable,str(VERIFICATION/'check_ordinary_typed_store.py'),str(path)],
                                out/(case+'-ordinary.log'),args.artifact_timeout)
            evidence = path/'ordinary-evidence.json'
            record = {'status':'fail','exit':code,'log_sha256':sha(log.encode())}
            if code == 0 and evidence.is_file():
                try:
                    doc = json.loads(evidence.read_text())
                    verified = json.loads((path/'evidence.json').read_text())
                    ok = (doc['exit'] == 0 and doc['total_cases'] == expected
                          and doc['cases'] == {'First':expected//2,'Second':expected//2}
                          and doc['ordinary_tree_packages'] == ['typed-store-consumer','igata-guest']
                          and doc['ordinary_generated_hashes'] == verified['ordinary_generated_hashes']
                          and doc['decoded_initial_declaration_native_checked'])
                except (ValueError,KeyError,TypeError,OSError):
                    ok = False
                record['evidence_sha256'] = sha(evidence.read_bytes())
            record['status'] = 'pass' if ok else 'fail'
        else:
            record = {'status':'blocked','reason':'actual stateful proof missing'}
        receipt['cases'][case] = record
        success &= ok
    case = 'i32-extra'
    path = out/case
    ok = False
    if previous['artifacts'].get(case,{}).get('status') == 'pass':
        code, log = execute([sys.executable,str(VERIFICATION/'check_ordinary_i32_extra.py'),str(path)],
                            out/(case+'-ordinary.log'),args.artifact_timeout)
        evidence = path/'ordinary-evidence.json'
        record = {'status':'fail','exit':code,'log_sha256':sha(log.encode())}
        if code == 0 and evidence.is_file():
            try:
                doc = json.loads(evidence.read_text())
                proof = json.loads((path/'evidence.json').read_text())
                ok = (doc['exit'] == 0 and doc['total_cases'] == 21504
                      and doc['cases'] == {k:3072 for k in proof['operators']}
                      and doc['ordinary_tree_packages'] == ['i32-extra-consumer','igata-guest']
                      and doc['ordinary_generated_hashes'] == proof['ordinary_generated_hashes']
                      and doc['raw_and_typed_native_apis'] is True)
            except (ValueError,TypeError,OSError,KeyError):
                ok = False
            record['evidence_sha256'] = sha(evidence.read_bytes())
        record['status'] = 'pass' if ok else 'fail'
    else:
        record = {'status':'blocked','reason':'additional i32 actual proof missing'}
    receipt['cases'][case] = record
    success &= ok
    case = 'bitcounts'
    path = out/case
    ok = False
    if previous['artifacts'].get(case,{}).get('status') == 'pass':
        code, log = execute([sys.executable,str(VERIFICATION/'check_ordinary_bitcounts.py'),str(path)],
                            out/(case+'-ordinary.log'),args.artifact_timeout)
        evidence = path/'ordinary-evidence.json'
        record = {'status':'fail','exit':code,'log_sha256':sha(log.encode())}
        if code == 0 and evidence.is_file():
            try:
                doc = json.loads(evidence.read_text()); proof = json.loads((path/'evidence.json').read_text())
                ok = (doc['exit']==0 and doc['total_cases']==9720 and doc['cases']=={k:1620 for k in proof['operators']}
                      and len(doc['test_values'])==135 and doc['ordinary_tree_packages']==['bitcount-consumer','igata-guest']
                      and doc['ordinary_generated_hashes']==proof['ordinary_generated_hashes'] and doc['raw_and_typed_native_apis'] is True)
            except (ValueError,TypeError,OSError,KeyError):
                ok = False
            record['evidence_sha256'] = sha(evidence.read_bytes())
        record['status'] = 'pass' if ok else 'fail'
    else:
        record = {'status':'blocked','reason':'actual bitcount proof missing'}
    receipt['cases'][case] = record
    success &= ok
    case = 'typed-bitcount'
    path = out/case
    ok = False
    if previous['artifacts'].get(case,{}).get('status') == 'pass':
        code, log = execute([sys.executable,str(VERIFICATION/'check_ordinary_typed_bitcount.py'),str(path)],
                            out/(case+'-ordinary.log'),args.artifact_timeout)
        evidence = path/'ordinary-evidence.json'
        record = {'status':'fail','exit':code,'log_sha256':sha(log.encode())}
        if code == 0 and evidence.is_file():
            try:
                doc = json.loads(evidence.read_text()); proof = json.loads((path/'evidence.json').read_text())
                ok = (doc['exit']==0 and doc['total_cases']==11340
                      and doc['cases']=={f['export']:1620 for f in proof['functions']}
                      and doc['ordinary_tree_packages']==['typed-bitcount-consumer','igata-guest']
                      and doc['ordinary_generated_hashes']==proof['ordinary_generated_hashes']
                      and doc['input_sha256']==proof['input_sha256'] and doc['decoded_sha256']==proof['decoded_sha256']
                      and doc['raw_and_typed_native_apis'] is True)
            except (ValueError,TypeError,OSError,KeyError,AttributeError):
                ok = False
            record['evidence_sha256'] = sha(evidence.read_bytes())
        record['status'] = 'pass' if ok else 'fail'
    else:
        record = {'status':'blocked','reason':'named bitcount actual proof missing'}
    receipt['cases'][case] = record
    success &= ok
    # The selected sidecar uses the same generated guest and prior ordinary
    # result for all seven named functions. This adds no ordinary dependency.
    case='typed-bitcount-sidecar'
    ok=False
    if (previous['artifacts'].get(case,{}).get('status')=='pass'
            and receipt['cases'].get('typed-bitcount',{}).get('status')=='pass'):
        try:
            proof_path=out/'typed-bitcount/evidence.json'
            proof=json.loads(proof_path.read_text()); side=json.loads((out/case/'evidence.json').read_text())
            ordinary=json.loads((out/'typed-bitcount/ordinary-evidence.json').read_text())
            ok=(check_typed_bitcount_sidecar_receipt(side,proof,sha(proof_path.read_bytes()))
                and ordinary['ordinary_generated_hashes']==side['identity']['ordinary_generated_hashes']
                and ordinary['ordinary_tree_packages']==['typed-bitcount-consumer','igata-guest']
                and ordinary['total_cases']==11340 and ordinary['exit']==0)
        except (OSError,ValueError,TypeError,KeyError,AttributeError):
            ok=False
    receipt['cases'][case]={'status':'pass' if ok else 'blocked',
                            'scope':'same exact ordinary seven-export artifact receipt; no added dependency'}
    success &= ok
    # The stateful sidecar reuses the two exact ordinary generated guest
    # receipts: no new native case or ordinary proof dependency.
    case='typed-store-sidecar'
    ok=previous['artifacts'].get(case,{}).get('status')=='pass'
    try:
        from verify_typed_store_sidecar_demo import validate
        for kind,expected in [('memory',768),('global',72)]:
            parent_path=out/'typed-store'/kind/'evidence.json'
            side=json.loads((out/case/kind/'evidence.json').read_text())
            ordinary=json.loads((out/'typed-store'/kind/'ordinary-evidence.json').read_text())
            ok &= (receipt['cases'].get('typed-store-'+kind,{}).get('status')=='pass'
                   and validate(side,json.loads(parent_path.read_text()),sha(parent_path.read_bytes()))
                   and ordinary['ordinary_generated_hashes']==side['identity']['ordinary_generated_hashes']
                   and ordinary['ordinary_tree_packages']==['typed-store-consumer','igata-guest']
                   and ordinary['total_cases']==expected and ordinary['exit']==0)
    except (OSError,ValueError,TypeError,KeyError,AttributeError,StopIteration):
        ok=False
    receipt['cases'][case]={'status':'pass' if ok else 'blocked','scope':'same exact two ordinary stateful artifacts; zero additional native cases'}
    success &= ok
    case='typed-division'
    path=out/case;ok=False
    if previous['artifacts'].get(case,{}).get('status')=='pass':
        code,log=execute([sys.executable,str(VERIFICATION/'check_ordinary_typed_division.py'),str(path)],
                         out/(case+'-ordinary.log'),args.artifact_timeout)
        evidence=path/'ordinary-evidence.json';record={'status':'fail','exit':code,'log_sha256':sha(log.encode())}
        if code==0 and evidence.is_file():
            try:
                doc=json.loads(evidence.read_text());proof=json.loads((path/'evidence.json').read_text())
                ok=(doc['exit']==0 and doc['total_cases']==12096 and doc['cases']=={f['export']:1728 for f in proof['functions']}
                    and doc['ordinary_tree_packages']==['typed-division-consumer','igata-guest']
                    and doc['ordinary_generated_hashes']==proof['ordinary_generated_hashes'])
            except (ValueError,TypeError,OSError,KeyError,AttributeError):
                ok=False
            record['evidence_sha256']=sha(evidence.read_bytes())
        record['status']='pass' if ok else 'fail'
    else:
        record={'status':'blocked','reason':'named division actual proof missing'}
    receipt['cases'][case]=record;success &= ok
    case='typed-division-sidecar';ok=False
    if (previous['artifacts'].get(case,{}).get('status')=='pass'
            and receipt['cases'].get('typed-division',{}).get('status')=='pass'):
        try:
            parent_path=out/'typed-division/evidence.json'
            side=json.loads((out/case/'evidence.json').read_text())
            ordinary=json.loads((out/'typed-division/ordinary-evidence.json').read_text())
            ok=(check_typed_division_sidecar_receipt(side,json.loads(parent_path.read_text()),sha(parent_path.read_bytes()))
                and ordinary['ordinary_generated_hashes']==side['identity']['ordinary_generated_hashes']
                and ordinary['ordinary_tree_packages']==['typed-division-consumer','igata-guest']
                and ordinary['total_cases']==12096 and ordinary['cases']['SignedWide']==1728 and ordinary['exit']==0)
        except (OSError,ValueError,TypeError,KeyError,AttributeError):
            ok=False
    receipt['cases'][case]={'status':'pass' if ok else 'blocked','scope':'same exact seven-export ordinary artifact; no added dependency'}
    success &= ok
    receipt['registered_suite_passed'] = success
    write_json(out / 'ordinary-suite.json', receipt)
    emit_aggregate_summary(receipt, 'ordinary', out / 'ordinary-suite.json')
    return 0 if success else 1


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--igata-bin', type=Path)
    parser.add_argument('--verus', type=Path)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--ordinary', action='store_true')
    parser.add_argument('--case-timeout', type=int, default=120)
    parser.add_argument('--artifact-timeout', type=int, default=1800)
    args = parser.parse_args()
    if args.ordinary:
        return ordinary_suite(args)
    if args.igata_bin is None or args.verus is None:
        parser.error('proof mode requires --igata-bin and --verus')
    args.igata_bin = args.igata_bin.resolve(strict=True)
    args.verus = args.verus.resolve(strict=True)
    return proof_suite(args)


if __name__ == '__main__':
    raise SystemExit(main())
