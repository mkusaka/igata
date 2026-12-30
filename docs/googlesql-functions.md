# GoogleSQL builtin inventory

The pinned v0.5.0 guest declares 577 function entries and 1,118 signatures.
Deduplication by exact spelling yields 555 names and 1081 distinct name and
signature pairs. Reproduce this list from the guest after building with
the GoogleSQL script and retaining the output directory.

```sh
bash scripts/googlesql.sh --output target/sql
cargo test --offline --manifest-path target/sql/Cargo.toml --lib builtin_inventory -- --ignored --nocapture
```

The categories track names, including internal operators. A native entry
means that a dispatch path exists for at least one overload. Type support,
argument restrictions and null handling can still vary by signature.
An analyzer rewrite is counted separately, even if its lowered expression
uses a native operation. See [the workload guide](large.md) for limits.

## Native expression, aggregate and analytic dispatch (375)

`$add`, `$and`, `$array_at_offset`, `$array_at_ordinal`, `$between`,
`$bitwise_and`, `$bitwise_left_shift`, `$bitwise_not`, `$bitwise_or`,
`$bitwise_right_shift`, `$bitwise_xor`, `$case_no_value`, `$case_with_value`,
`$count_star`, `$divide`, `$equal`, `$extract`, `$extract_date`,
`$extract_datetime`, `$extract_time`, `$greater`, `$greater_or_equal`, `$in`,
`$in_array`, `$interval`, `$is_distinct_from`, `$is_false`,
`$is_not_distinct_from`, `$is_null`, `$is_true`, `$less`, `$less_or_equal`,
`$like`, `$make_array`, `$multiply`, `$not`, `$not_equal`, `$or`,
`$safe_array_at_offset`, `$safe_array_at_ordinal`, `$safe_subscript_with_key`,
`$subscript`, `$subscript_with_key`, `$subtract`, `$unary_minus`, `abs`, `acos`,
`acosh`, `add_months`, `any_value`, `apply`, `approx_cosine_distance`,
`approx_count_distinct`, `approx_dot_product`, `approx_euclidean_distance`,
`approx_quantiles`, `approx_top_count`, `approx_top_sum`, `array_agg`,
`array_avg`, `array_concat`, `array_concat_agg`, `array_distinct`,
`array_filter`, `array_find`, `array_find_all`, `array_first`, `array_first_n`,
`array_includes`, `array_includes_all`, `array_includes_any`,
`array_is_distinct`, `array_last`, `array_last_n`, `array_length`, `array_max`,
`array_min`, `array_offset`, `array_offsets`, `array_remove_first_n`,
`array_remove_last_n`, `array_reverse`, `array_slice`, `array_sum`,
`array_to_string`, `array_transform`, `array_zip`, `ascii`, `asin`, `asinh`,
`atan`, `atan2`, `atanh`, `avg`, `bit_and`, `bit_cast_to_bytes`,
`bit_cast_to_double`, `bit_cast_to_int64`, `bit_count`, `bit_or`, `bit_xor`,
`bool`, `bool_array`, `byte_length`, `cbrt`, `ceil`, `char_length`, `chr`,
`coalesce`, `code_points_to_bytes`, `code_points_to_string`, `concat`, `corr`,
`cos`, `cosh`, `cosine_distance`, `cot`, `coth`, `count`, `countif`, `covar_pop`,
`covar_samp`, `csc`, `csch`, `cume_dist`, `current_date`, `current_datetime`,
`current_time`, `current_timestamp`, `date`, `date_add`, `date_bucket`,
`date_diff`, `date_from_unix_date`, `date_sub`, `date_trunc`, `datetime`,
`datetime_add`, `datetime_bucket`, `datetime_diff`, `datetime_sub`,
`datetime_trunc`, `dense_rank`, `div`, `dot_product`, `edit_distance`,
`elementwise_avg`, `elementwise_sum`, `ends_with`, `error`, `euclidean_distance`,
`exp`, `farm_fingerprint`, `first_value`, `flatten`, `float64`, `float64_array`,
`floor`, `format`, `format_date`, `format_datetime`, `format_time`,
`format_timestamp`, `from_base32`, `from_base64`, `from_hex`, `generate_array`,
`generate_date_array`, `generate_range_array`, `generate_timestamp_array`,
`generate_uuid`, `greatest`, `ieee_divide`, `if`, `iferror`, `ifnull`, `initcap`,
`instr`, `int64`, `int64_array`, `is_inf`, `is_nan`, `iserror`,
`jarowinkler_similarity`, `json_array`, `json_array_append`, `json_array_insert`,
`json_contains`, `json_exists`, `json_exists_all`, `json_exists_any`,
`json_extract`, `json_extract_array`, `json_extract_scalar`,
`json_extract_string_array`, `json_flatten`, `json_keys`, `json_object`,
`json_query`, `json_query_array`, `json_remove`, `json_set`, `json_strip_nulls`,
`json_type`, `json_value`, `json_value_array`, `justify_days`, `justify_hours`,
`justify_interval`, `l1_norm`, `l2_norm`, `lag`, `last_day`, `last_value`,
`lax_bool`, `lax_bool_array`, `lax_float64`, `lax_float64_array`, `lax_int64`,
`lax_int64_array`, `lax_string`, `lax_string_array`, `lead`, `least`, `left`,
`length`, `ln`, `log`, `log10`, `logical_and`, `logical_or`, `lower`, `lpad`,
`ltrim`, `make_interval`, `manhattan_distance`, `map_cardinality`,
`map_contains_key`, `map_delete`, `map_empty`, `map_entries_sorted`,
`map_entries_unsorted`, `map_filter`, `map_from_array`, `map_get`, `map_insert`,
`map_insert_or_replace`, `map_keys_sorted`, `map_keys_unsorted`, `map_replace`,
`map_values_sorted`, `map_values_sorted_by_key`, `map_values_unsorted`, `max`,
`md5`, `min`, `mod`, `months_between`, `next_day`, `normalize`,
`normalize_and_casefold`, `nth_value`, `ntile`, `nullif`, `nulliferror`,
`nullifzero`, `parse_bignumeric`, `parse_date`, `parse_datetime`, `parse_json`,
`parse_numeric`, `parse_time`, `parse_timestamp`, `percent_rank`,
`percentile_cont`, `percentile_disc`, `pi`, `pi_bignumeric`, `pi_numeric`, `pow`,
`rand`, `range`, `range_bucket`, `range_contains`, `range_end`,
`range_intersect`, `range_is_end_unbounded`, `range_is_start_unbounded`,
`range_overlaps`, `range_start`, `rank`, `regexp_contains`, `regexp_extract`,
`regexp_extract_all`, `regexp_extract_groups`, `regexp_instr`, `regexp_match`,
`regexp_replace`, `repeat`, `replace`, `reverse`, `right`, `round`, `row_number`,
`rpad`, `rtrim`, `safe_add`, `safe_convert_bytes_to_string`, `safe_divide`,
`safe_multiply`, `safe_negate`, `safe_subtract`, `safe_to_json`, `sec`, `sech`,
`sha1`, `sha256`, `sha512`, `sign`, `sin`, `sinh`, `soundex`, `split`,
`split_substr`, `sqrt`, `starts_with`, `stddev_pop`, `stddev_samp`, `string`,
`string_agg`, `string_array`, `strpos`, `substr`, `sum`, `tan`, `tanh`, `time`,
`time_add`, `time_diff`, `time_sub`, `time_trunc`, `timestamp`, `timestamp_add`,
`timestamp_bucket`, `timestamp_diff`, `timestamp_from_unix_micros`,
`timestamp_from_unix_millis`, `timestamp_from_unix_seconds`, `timestamp_micros`,
`timestamp_millis`, `timestamp_seconds`, `timestamp_sub`, `timestamp_trunc`,
`to_base32`, `to_base64`, `to_code_points`, `to_hex`, `to_json`,
`to_json_string`, `to_seconds_interval`, `translate`, `trim`, `trunc`, `unicode`,
`unix_date`, `unix_micros`, `unix_millis`, `unix_seconds`, `upper`, `var_pop`,
`var_samp`, `zeroifnull`, `zstd_compress`, `zstd_decompress_to_bytes`,
`zstd_decompress_to_string`.

## Resolved by the guest or a dedicated plan node (35)

`$concat_op`, `$eq_all`, `$eq_all_array`, `$eq_any`, `$eq_any_array`, `$ge_all`,
`$ge_all_array`, `$ge_any`, `$ge_any_array`, `$gt_all`, `$gt_all_array`,
`$gt_any`, `$gt_any_array`, `$le_all`, `$le_all_array`, `$le_any`,
`$le_any_array`, `$like_all`, `$like_all_array`, `$like_any`, `$like_any_array`,
`$lt_all`, `$lt_all_array`, `$lt_any`, `$lt_any_array`, `$ne_all`,
`$ne_all_array`, `$ne_any`, `$ne_any_array`, `$not_like_all`,
`$not_like_all_array`, `$not_like_any`, `$not_like_any_array`, `grouping`,
`typeof`.

## Geography and S2 dispatch (74)\n\nSee the [geographic query notes](large.md#geographic-queries) for shape and overload limits.

`s2_cellidfrompoint`, `s2_coveringcellids`, `st_angle`, `st_area`, `st_asbinary`,
`st_asgeojson`, `st_askml`, `st_astext`, `st_azimuth`, `st_boundary`,
`st_boundingbox`, `st_buffer`, `st_bufferwithtolerance`, `st_centroid`,
`st_centroid_agg`, `st_closestpoint`, `st_clusterdbscan`, `st_contains`,
`st_convexhull`, `st_coveredby`, `st_covers`, `st_difference`, `st_dimension`,
`st_disjoint`, `st_distance`, `st_dump`, `st_dumppoints`, `st_dwithin`,
`st_endpoint`, `st_equals`, `st_extent`, `st_exteriorring`, `st_geogfrom`,
`st_geogfromgeojson`, `st_geogfromkml`, `st_geogfromtext`, `st_geogfromwkb`,
`st_geogpoint`, `st_geogpointfromgeohash`, `st_geohash`, `st_geometrytype`,
`st_hausdorffdistance`, `st_hausdorffdwithin`, `st_interiorrings`,
`st_intersection`, `st_intersects`, `st_intersectsbox`, `st_isclosed`,
`st_iscollection`, `st_isempty`, `st_isring`, `st_length`,
`st_lineinterpolatepoint`, `st_linelocatepoint`, `st_linesubstring`,
`st_makeline`, `st_makepolygon`, `st_makepolygonoriented`, `st_maxdistance`,
`st_nearest_neighbors`, `st_numgeometries`, `st_numpoints`, `st_perimeter`,
`st_pointn`, `st_simplify`, `st_snaptogrid`, `st_startpoint`, `st_touches`,
`st_unaryunion`, `st_union`, `st_union_agg`, `st_within`, `st_x`, `st_y`.

## Graph elements and paths awaiting execution (25)

`$dynamic_property_equals`, `$is_dest_node`, `$is_source_node`, `$path_concat`,
`$unchecked_path`, `$unchecked_path_concat`, `all_different`,
`destination_node_id`, `edges`, `element_definition_name`,
`element_definition_name_is`, `element_id`, `is_acyclic`, `is_simple`,
`is_trail`, `labels`, `nodes`, `path`, `path_first`, `path_last`, `path_length`,
`property_exists`, `property_names`, `same`, `source_node_id`.

## Protocol buffer operations awaiting execution (8)

`$proto_map_at_key`, `$safe_proto_map_at_key`, `enum_value_descriptor_proto`,
`from_proto`, `proto_default_if_null`, `proto_map_contains_key`,
`proto_modify_map`, `to_proto`.

## Additional numeric widths awaiting execution (20)

`bit_cast_to_float`, `bit_cast_to_int32`, `bit_cast_to_uint32`,
`bit_cast_to_uint64`, `float32`, `float32_array`, `int32`, `int32_array`,
`lax_float32`, `lax_float32_array`, `lax_int32`, `lax_int32_array`, `lax_uint32`,
`lax_uint32_array`, `lax_uint64`, `lax_uint64_array`, `uint32`, `uint32_array`,
`uint64`, `uint64_array`.

## Pattern matching and measures awaiting execution (10)

`AGG`, `classifier`, `first`, `is_first`, `is_last`, `last`, `match_number`,
`match_row_number`, `next`, `prev`.

## Identity, encryption and UUID operations awaiting execution (8)

`deterministic_decrypt_bytes`, `deterministic_decrypt_string`,
`deterministic_encrypt`, `fpe_decrypt`, `fpe_encrypt`, `new_uuid`,
`secure_context`, `session_user`.
