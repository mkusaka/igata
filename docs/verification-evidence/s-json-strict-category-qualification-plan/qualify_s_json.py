"""Source-only, standalone format-qualification proposal.
NOT an acceptance parser, runner, or authorization to execute.
The two parent-pinned S files are the only recognized diagnostic source identities.
No complete producer schema/status/diagnostic identity has been qualified.
"""
import hashlib
import json

RAW_LIMIT = 256 * 1024
META_LIMIT = 4096
MAX_DEPTH = 24
MAX_RECORDS = 32
MAX_SPANS = 64
MAX_CHILD_DEPTH = 8
MAX_EXCERPT_LINES = 64
MAX_FUNC_DETAILS = 256
MAX_FUNC_NOTES = 512

SOURCE_PINS = {
    1: (13043, "3249a351fc2f274a591a274207299b26c02f5ead0c36ebfdef8a3ea83099740a"),
    2: (1700, "f532d1ddfc39dc7c0dcd497e3deffc35d1a20eaeb9d46ed1daf6355248d0a50a"),
    3: (352, "e57f2a7147ddc23b3b85e5b4a69dc72bf8346f30acea5426c3a551bf890dfd7f"),
}
INTENDED_START_LINES = (8, 11, 14, 17, 20, 23, 26, 29, 32, 35, 38)
INTENDED_START_COLUMN = 13

# Only names observed in the public producer or official test structures.
# Presence/type reporting is not an assertion that the complete schema is known.
ROOT_FIELDS = ("verification-results", "func-details", "times-ms", "verus")
# Exact public pinned VerusBuildInfo::to_json type shape. Values are not reported.
VERUS_FIELDS = ("profile", "version", "toolchain", "commit", "platform")
PLATFORM_FIELDS = ("os", "arch")
FUNC_FIELDS = ("obligation_proof_notes", "failed_proof_notes")
SUMMARY_FIELDS = ("verified", "errors", "is-verifying-entire-crate", "success",
                  "encountered-error", "encountered-vir-error")
DIAG_FIELDS = ("level", "message", "code", "spans", "children", "rendered")
TOP_DIAG_FIELDS = DIAG_FIELDS + ("$message_type",)
CODE_FIELDS = ("code", "explanation")
SPAN_FIELDS = ("file_name", "line_start", "line_end", "column_start",
               "column_end", "byte_start", "byte_end", "is_primary",
               "label", "text", "suggested_replacement", "suggestion_applicability", "expansion")
EXPANSION_FIELDS = ("span", "macro_decl_name", "def_site_span")
APPLICABILITY = ("MachineApplicable", "MaybeIncorrect", "HasPlaceholders", "Unspecified")
TEXT_FIELDS = ("text", "highlight_start", "highlight_end")
LEVELS = {"error": 1, "warning": 2, "note": 3, "failure-note": 4, "help": 5}
# Exact public pinned source constants, private comparisons only for the
# separately scoped single false-postcondition format observation.
CATEGORY_UNKNOWN = 0
CATEGORY_EXACT_POSTCONDITION = 1
CATEGORY_EXACT_TERMINAL_COUNT = 2
POST_MESSAGE = "postcondition not satisfied"
POST_LABEL = "failed this postcondition"
SECONDARY_LABEL = "at the end of the function body"
TERMINAL_MESSAGE = "aborting due to 1 previous error"
EXACT_SPAN_FORM = [4,3,3,3,3,3,3,2,4,5,1,1,1]
# Type indices: absent=0, null=1, bool=2, int=3, str=4, list=5, object=6.
FIXED_LIMITS = ("none", "timeout", "oom", "resource", "capture", "guard")
FIXED_MODES = ("positive", "negative", "negative_single")


class Stop(Exception):
    pass


def stop(reason):
    # Only fixed literals from this source are passed to stop().
    raise Stop(reason)


def sha(b):
    return hashlib.sha256(b).hexdigest()


def type_id(x):
    t = type(x)
    return {type(None): 1, bool: 2, int: 3, str: 4, list: 5, dict: 6}.get(t, 7)


def count_int(x):
    return type(x) is int and 0 <= x <= 2147483647


def pairs(items):
    result = {}
    for k, v in items:
        if k in result:
            stop("duplicate_key")
        result[k] = v
    return result


def number(s):
    if len(s) > 12:
        stop("number_bound")
    result = int(s)
    if not -2147483648 <= result <= 2147483647:
        stop("number_bound")
    return result


def no_float(_):
    # No floating/nonfinite numeric field is qualified.
    stop("numeric_type_unqualified")


def depth_guard(s):
    quoted = escaped = False
    depth = 0
    for ch in s:
        if quoted:
            if escaped:
                escaped = False
            elif ch == "\\":
                escaped = True
            elif ch == '"':
                quoted = False
        elif ch == '"':
            quoted = True
        elif ch in "[{":
            depth += 1
            if depth > MAX_DEPTH:
                stop("json_depth")
        elif ch in "]}":
            depth -= 1
            if depth < 0:
                stop("malformed_json")
    if quoted or escaped or depth:
        stop("malformed_json")


def decode(b):
    try:
        s = b.decode("utf-8", "strict")
    except UnicodeError:
        stop("utf8")
    depth_guard(s)
    try:
        return json.loads(s, object_pairs_hook=pairs, parse_int=number,
                          parse_float=no_float, parse_constant=no_float)
    except Stop:
        raise
    except (ValueError, RecursionError, OverflowError):
        stop("malformed_json")


def shape(obj, keys):
    if type(obj) is not dict:
        stop("object_required")
    # Report only types in the fixed, public-source field order and unknown count.
    # Neither unknown field names nor any field values are included here.
    unknown = sum(k not in keys for k in obj)
    return [[type_id(obj[k]) if k in obj else 0 for k in keys], unknown]


def stream_identity(b, complete):
    if type(b) is not bytes or type(complete) is not bool:
        stop("capture_metadata")
    # The hash always identifies the received buffer, not a purported full stream.
    # For an over-cap input no digest is computed.
    return [len(b), sha(b) if len(b) <= RAW_LIMIT else None, complete]


def valid_map(source_map):
    if type(source_map) is not dict or len(source_map) > len(SOURCE_PINS):
        stop("source_manifest")
    seen = set()
    for path, item in source_map.items():
        # Path values are only used for exact comparison, never emitted.
        if type(path) is not str or not path or type(item) is not tuple or len(item) != 2:
            stop("source_manifest")
        sid, data = item
        if type(sid) is not int or sid not in SOURCE_PINS or sid in seen:
            stop("source_manifest")
        size, digest = SOURCE_PINS[sid]
        if type(data) is not bytes or len(data) != size or sha(data) != digest:
            stop("source_manifest")
        seen.add(sid)


def raw_text_flags(b, start, end, coords, entries):
    # Explicitly HYPOTHETICAL geometry checks. These do not assert rustc/Verus
    # byte/column conventions. They must not be used as acceptance authority.
    in_range = 0 <= start <= end <= len(b)
    if not in_range:
        return [False, False, False, False]
    try:
        a = b[:start].decode("utf-8", "strict")
        z = b[:end].decode("utf-8", "strict")
        whole = b.decode("utf-8", "strict")
    except UnicodeError:
        return [True, False, False, False]
    def point(prefix):
        return (prefix.count("\n") + 1, len(prefix.rsplit("\n", 1)[-1]) + 1)
    ls, le, cs, ce = coords
    coord_match = point(a) == (ls, cs) and point(z) == (le, ce)
    lines = whole.split("\n")
    excerpt_match = (
        1 <= ls <= le <= len(lines) and len(entries) == le - ls + 1
        and all(entry["text"] == lines[ls + i - 1]
                and 1 <= entry["highlight_start"] <= entry["highlight_end"] <= len(entry["text"]) + 1
                for i, entry in enumerate(entries))
    )
    return [True, True, coord_match, excerpt_match]


def span_record(obj, source_map, stats):
    stats["spans"] += 1
    if stats["spans"] > MAX_SPANS:
        stop("span_cap")
    form, unknown = shape(obj, SPAN_FIELDS)
    stats["unknown_fields"] += unknown
    if unknown:
        stop("unknown_span_field")
    keys = ("line_start", "line_end", "column_start", "column_end",
            "byte_start", "byte_end")
    if (type(obj.get("file_name")) is not str or
            not all(count_int(obj.get(k)) for k in keys) or
            type(obj.get("is_primary")) is not bool or
            "label" not in obj or type_id(obj["label"]) not in (1, 4) or
            type(obj.get("text")) is not list or
            any(k not in obj for k in ("suggested_replacement", "suggestion_applicability", "expansion")) or
            type_id(obj["suggested_replacement"]) not in (1, 4) or
            type_id(obj["suggestion_applicability"]) not in (1, 4) or
            type_id(obj["expansion"]) not in (1, 6)):
        stop("span_shape_unqualified")
    # Pinned upstream Rust emitter option types are public, but their contents
    # and recursive source geometry are not qualified. Never export payloads.
    if obj["suggestion_applicability"] is not None and obj["suggestion_applicability"] not in APPLICABILITY:
        stop("suggestion_applicability_unqualified")
    if obj["suggested_replacement"] is not None or obj["suggestion_applicability"] is not None:
        stop("span_suggestion_unqualified")
    if obj["expansion"] is not None:
        ef, eu = shape(obj["expansion"], EXPANSION_FIELDS)
        stats["unknown_fields"] += eu
        if eu:
            stop("unknown_macro_expansion_field")
        if ef != [6, 4, 6]:
            stop("macro_expansion_shape_unqualified")
        # The recursive expansion/definition-site provenance is separately
        # unqualified. A known shallow shape never admits it as a span.
        stop("span_expansion_unqualified")
    entries = obj["text"]
    if len(entries) > MAX_EXCERPT_LINES:
        stop("excerpt_cap")
    for entry in entries:
        tf, tu = shape(entry, TEXT_FIELDS)
        stats["unknown_fields"] += tu
        if tu:
            stop("unknown_excerpt_field")
        if tf != [4, 3, 3] or not all(count_int(entry[k]) for k in TEXT_FIELDS[1:]):
            stop("excerpt_shape_unqualified")
    identity = source_map.get(obj["file_name"])
    if identity is None:
        # Do not output the filename or any unpinned source text or offsets.
        stop("unknown_source")
    sid, data = identity
    vals = [obj[k] for k in keys]
    # Pinned source offsets and line/column numbers only; no snippet/label/path.
    flags = raw_text_flags(data, vals[4], vals[5], vals[:4], entries)
    # Explicitly check basic bounds independently of the geometry hypothesis.
    if not flags[0] or not flags[1]:
        stop("source_range")
    # Never export arbitrary coordinates from an unresolved geometry mismatch.
    # A mismatch reports fixed counters only; it is still unqualified, not proof.
    if not flags[2] or not flags[3]:
        stats["geometry_mismatch"] += 1
        stop("source_geometry_unqualified")
    return [sid, form, vals, obj["is_primary"], len(entries), flags]


def diagnostic_category(obj, spans, depth, mode):
    # Shape-only metadata plus private exact comparison to official literals.
    # No message/label strings or their digests are returned. All other
    # diagnostic records remain unqualified; no unspanned-error exemption.
    if (mode != "negative_single" or depth != 0 or obj["level"] != "error" or
            obj["code"] is not None or obj["children"] or type(obj["rendered"]) is not str):
        return CATEGORY_UNKNOWN
    if obj["message"] == TERMINAL_MESSAGE and spans == []:
        return CATEGORY_EXACT_TERMINAL_COUNT
    if obj["message"] != POST_MESSAGE or len(spans) != 2:
        return CATEGORY_UNKNOWN
    expected = [
        [3, EXACT_SPAN_FORM, [7,7,7,47,225,265], False, 1, [True,True,True,True]],
        [3, EXACT_SPAN_FORM, [8,8,13,56,278,321], True, 1, [True,True,True,True]],
    ]
    if (spans != expected or obj["spans"][0]["label"] != SECONDARY_LABEL or
            obj["spans"][1]["label"] != POST_LABEL):
        return CATEGORY_UNKNOWN
    return CATEGORY_EXACT_POSTCONDITION


def diagnostic_record(obj, source_map, stats, depth=0, mode=None):
    stats["records"] += 1
    stats["top_records" if depth == 0 else "child_records"] += 1
    if stats["records"] > MAX_RECORDS or depth > MAX_CHILD_DEPTH:
        stop("diagnostic_cap")
    # Rustc EmitTyped adds a top-level discriminator, while Diagnostic.children
    # are plain Diagnostics. Exact official producer source is not the same
    # thing as an actual observed full-stream schema.
    fields = TOP_DIAG_FIELDS if depth == 0 else DIAG_FIELDS
    form, unknown = shape(obj, fields)
    stats["unknown_fields"] += unknown
    if unknown:
        stop("unknown_diagnostic_field")
    if (type(obj.get("level")) is not str or type(obj.get("message")) is not str or
            type(obj.get("spans")) is not list or type(obj.get("children")) is not list or
            "code" not in obj or type_id(obj["code"]) not in (1, 6) or
            "rendered" not in obj or type_id(obj["rendered"]) not in (1, 4)):
        stop("diagnostic_shape_unqualified")
    if depth == 0 and (type(obj.get("$message_type")) is not str or obj["$message_type"] != "diagnostic"):
        stop("diagnostic_message_type_unqualified")
    if obj["code"] is not None:
        cf, cu = shape(obj["code"], CODE_FIELDS)
        stats["unknown_fields"] += cu
        if cu:
            stop("unknown_diagnostic_code_field")
        if cf[0] != 4 or cf[1] not in (1, 4):
            stop("diagnostic_code_shape_unqualified")
    lvl = LEVELS.get(obj["level"], 0)
    if not lvl:
        stop("unknown_level")
    # Any warning record stops immediately. No warning can become a qualified
    # observation by virtue of being nested or appearing in rendered text.
    if lvl == LEVELS["warning"]:
        stop("warning_level")
    # No raw message classification is guessed. Even known levels have
    # UNQUALIFIED diagnostic category/identity in this draft.
    if lvl == LEVELS["error"] and depth == 0:
        stats["top_errors"] += 1
    spans = [span_record(x, source_map, stats) for x in obj["spans"]]
    kids = [diagnostic_record(x, source_map, stats, depth + 1, mode) for x in obj["children"]]
    return [lvl, diagnostic_category(obj, spans, depth, mode), form, spans, kids]


def observe_func_details(obj, receipt):
    # Public pinned FuncDetails serializes two HashSet<String> fields.
    # Dynamic function names and note values are never included in the receipt.
    if type(obj) is not dict:
        stop("func_details_shape_unqualified")
    stats = {"entries": len(obj), "observed_entries": 0,
             "exact_value_shapes": 0, "unknown_fields": 0,
             "note_counts": [0, 0], "scan_complete": False}
    receipt["func_details_shape"] = stats
    if stats["entries"] > MAX_FUNC_DETAILS:
        stop("func_details_cap")
    for item in obj.values():
        stats["observed_entries"] += 1
        form, unknown = shape(item, FUNC_FIELDS)
        stats["unknown_fields"] += unknown
        if unknown:
            stop("unknown_func_details_field")
        if form != [5, 5]:
            stop("func_details_value_shape_unqualified")
        for i, key in enumerate(FUNC_FIELDS):
            notes = item[key]
            if (sum(stats["note_counts"]) + len(notes)) > MAX_FUNC_NOTES:
                stop("func_notes_cap")
            if any(type(note) is not str for note in notes):
                stop("func_note_type_unqualified")
            if len(set(notes)) != len(notes):
                stop("func_note_duplicate_unqualified")
            stats["note_counts"][i] += len(notes)
        stats["exact_value_shapes"] += 1
    stats["scan_complete"] = True
    # Even exact structural types/cardinality do not qualify note semantics,
    # the full output schema, or the proof result. No execution eligibility is returned.
    return stats


def qualify(mode, stdout, stderr, *, stdout_complete, stderr_complete,
            exit_code, signal, limit, source_map):
    """Pure observation only. No files, execution, parser-gate modification.
    Never returns proof credit or negative-run eligibility.
    All unverified full-schema/status questions are intentional stops.
    """
    receipt = {"kind": "format_qualification_only", "proof_credit": 0,
               "negative_eligible": False, "status": "stopped"}
    try:
        if type(mode) is not str or mode not in FIXED_MODES:
            stop("mode")
        receipt["mode"] = mode
        if (type(exit_code) not in (int, type(None)) or type(signal) not in (int, type(None)) or
            (exit_code is not None and not count_int(exit_code)) or
            (signal is not None and not count_int(signal)) or
            type(limit) is not str or limit not in FIXED_LIMITS):
            stop("process_metadata")
        receipt["process"] = [exit_code, signal, limit]
        receipt["out"] = stream_identity(stdout, stdout_complete)
        receipt["err"] = stream_identity(stderr, stderr_complete)
        if not stdout_complete or not stderr_complete:
            stop("capture_incomplete")
        if len(stdout) + len(stderr) > RAW_LIMIT:
            stop("capture_cap")
        if signal is not None or limit != "none":
            stop("process_limited")
        if exit_code != (0 if mode == "positive" else 1):
            stop("unexpected_exit")
        valid_map(source_map)
        root = decode(stdout)
        receipt["root_shape"] = shape(root, ROOT_FIELDS)
        if receipt["root_shape"][1]:
            stop("unknown_stdout_field")
        if "times-ms" in root:
            # No --time in the proposed scope. Do not assume this field is safe.
            stop("timing_schema_unqualified")
        # The pinned stdout producer always includes this build-info object.
        # This validates the documented type shape only, not build identity.
        if "verus" not in root:
            stop("verus_metadata_missing")
        build_info = root["verus"]
        if type(build_info) is not dict:
            stop("verus_shape_unqualified")
        receipt["verus_shape"] = shape(build_info, VERUS_FIELDS)
        if receipt["verus_shape"][1]:
            stop("unknown_verus_field")
        if receipt["verus_shape"][0] != [4, 4, 4, 4, 6]:
            stop("verus_shape_unqualified")
        receipt["platform_shape"] = shape(build_info["platform"], PLATFORM_FIELDS)
        if receipt["platform_shape"][1]:
            stop("unknown_platform_field")
        if receipt["platform_shape"][0] != [4, 4]:
            stop("platform_shape_unqualified")
        summary = root.get("verification-results")
        receipt["summary_shape"] = shape(summary, SUMMARY_FIELDS)
        if receipt["summary_shape"][1]:
            stop("unknown_summary_field")
        if receipt["summary_shape"][0] != [3, 3, 2, 2, 2, 2]:
            stop("summary_shape_unqualified")
        verified, errors = summary["verified"], summary["errors"]
        if not count_int(verified) or not count_int(errors):
            stop("summary_count_type")
        receipt["summary"] = [summary[k] for k in SUMMARY_FIELDS]
        expected_errors = {"positive": 0, "negative": 11, "negative_single": 1}[mode]
        if verified != 7 or errors != expected_errors:
            stop("summary_count")
        if not summary["is-verifying-entire-crate"]:
            stop("partial_crate")
        # A positive contradictory status or VIR error is always stopped.
        # Negative status semantics are NOT inferred from positive or exit code.
        if summary["encountered-vir-error"]:
            stop("vir_error")
        if mode == "positive" and (not summary["success"] or summary["encountered-error"]):
            stop("positive_status_conflict")
        if mode == "negative_single":
            # The public producer's success field is false for nonzero error count.
            # Other negative status/diagnostic identity remains unqualified.
            if summary["success"] or not summary["encountered-error"]:
                stop("negative_single_status_conflict")
            if "func-details" not in root:
                stop("func_details_missing")
            observe_func_details(root["func-details"], receipt)
        stats = {"records": 0, "top_records": 0, "child_records": 0, "spans": 0,
                 "top_errors": 0, "unknown_fields": 0, "geometry_mismatch": 0,
                 "scan_complete": False}
        # All counts are observed prefixes unless scan_complete is true.
        receipt["diag_counts"] = stats
        receipt["diags"] = []
        if stderr:
            # A nonempty stream must be complete newline-separated JSON records.
            # Exact producer framing remains unqualified; CR/blank tolerated nowhere.
            if not stderr.endswith(b"\n"):
                stop("stderr_framing")
            lines = stderr[:-1].split(b"\n")
            if len(lines) > MAX_RECORDS:
                stop("diagnostic_cap")
            for b in lines:
                if not b or b.endswith(b"\r") or not b.strip():
                    stop("stderr_framing")
                receipt["diags"].append(diagnostic_record(decode(b), source_map, stats, mode=mode))
            stats["scan_complete"] = True
            if mode == "positive":
                stop("positive_diagnostic_unqualified")
            if mode == "negative_single":
                # Observe only primary spans of top-level error records from the
                # separately pinned one-witness fixture. This is not a proof gate.
                primary = [span for diag in receipt["diags"] if diag[0] == LEVELS["error"]
                           for span in diag[3] if span[3]]
                matches = sum(span[0] == 3 and span[2][0] == 8 and span[2][2] == 13
                              for span in primary)
                receipt["single_primary_shape"] = {
                    "target_count": matches, "other_count": len(primary) - matches,
                    "all_scanned": True}
                if stats["top_errors"] not in (1, 2):
                    stop("diagnostic_count")
                if matches != 1 or len(primary) != 1:
                    stop("negative_single_primary_unqualified")
                # Only this separately scoped one-witness observation may
                # distinguish one exact final count-message from one preceding
                # exact postcondition candidate. No broad error-count waiver.
                if (stats["records"] != 2 or stats["top_records"] != 2 or
                        stats["top_errors"] != 2 or stats["child_records"] != 0 or
                        stats["spans"] != 2 or stats["unknown_fields"] != 0 or
                        stats["geometry_mismatch"] != 0 or
                        [diag[1] for diag in receipt["diags"]] !=
                            [CATEGORY_EXACT_POSTCONDITION, CATEGORY_EXACT_TERMINAL_COUNT]):
                    stop("negative_single_category_unqualified")
                receipt["category_observation"] = {
                    "one_exact_postcondition_candidate": True,
                    "one_exact_terminal_count_record": True,
                    "solver_errors": 1, "top_error_level_records": 2}
                # This remains a qualification-only stop, not a proof verdict.
                stop("negative_single_known_category_shape_observed_unqualified")
            if stats["top_errors"] != errors:
                stop("diagnostic_count")
            # The exact independent negative diagnostic identity/span/abort schema
            # is NOT known and no partial-negative qualification is credited.
            stop("negative_diagnostic_schema_unqualified")
        stats["scan_complete"] = True
        if mode in ("negative", "negative_single"):
            stop("negative_diagnostics_missing")
        if "func-details" in root:
            observe_func_details(root["func-details"], receipt)
            stop("func_details_shape_observed_unqualified")
        # No absence-only synthetic case is a valid full-stream positive.
        stop("full_schema_unqualified")
    except Stop as e:
        receipt["reason"] = e.args[0]
    except (ValueError, TypeError, KeyError, OverflowError, RecursionError):
        # No exception text, raw JSON values, paths, or source text can escape.
        receipt["reason"] = "observation_error"
    return bounded_receipt(receipt)


def bounded_receipt(receipt):
    # Internal only. The caller supplies our fixed-key/type metadata, never JSON
    # records or any untrusted strings from the producer.
    if len(json.dumps(receipt, sort_keys=True, separators=(",", ":")).encode("ascii")) > META_LIMIT:
        # Cap refusal, not an accepted truncated diagnostic inventory.
        return {"kind": "format_qualification_only", "proof_credit": 0,
                "negative_eligible": False, "status": "stopped",
                "reason": "metadata_cap",
                "out": receipt.get("out"), "err": receipt.get("err")}
    return receipt
