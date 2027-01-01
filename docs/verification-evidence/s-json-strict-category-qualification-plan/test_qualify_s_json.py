"""Synthetic rejection controls only; NOT executed.
The minimal summary and public build-info type-shape subset are deliberately
unqualified, NOT a producer mock or claimed accepted full-stream control.
"""
import json
import unittest
from qualify_s_json import (qualify, bounded_receipt, RAW_LIMIT, META_LIMIT,
                            MAX_FUNC_DETAILS, MAX_FUNC_NOTES)

def bare(**kw):
    x = {"verified": 7, "errors": 0, "is-verifying-entire-crate": True,
         "success": True, "encountered-error": False, "encountered-vir-error": False}
    x.update(kw)
    # Synthetic string values solely exercise the publicly known type shape.
    # They are intentionally not Verus build identity or full producer output.
    build = {"profile": "synthetic_profile", "version": "synthetic_version",
             "toolchain": "synthetic_toolchain", "commit": "synthetic_commit",
             "platform": {"os": "synthetic_os", "arch": "synthetic_arch"}}
    return {"verification-results": x, "verus": build}

def dump(x):
    return json.dumps(x, ensure_ascii=True, separators=(",", ":")).encode("ascii")

def observe(out=None, err=b"", **kw):
    opts = {"stdout_complete": True, "stderr_complete": True, "exit_code": 0,
            "signal": None, "limit": "none", "source_map": {}}
    opts.update(kw)
    return qualify("positive", dump(bare()) if out is None else out, err, **opts)

def diagnostic(level="error", child=False, **kw):
    x = {"level": level, "message": "synthetic public placeholder",
         "code": None, "spans": [], "children": [], "rendered": None}
    if not child:
        x["$message_type"] = "diagnostic"
    x.update(kw)
    return x

class SyntheticRejectionOnly(unittest.TestCase):
    def reject(self, receipt, reason):
        self.assertEqual(receipt["status"], "stopped")
        self.assertEqual(receipt["reason"], reason)
        self.assertEqual(receipt["proof_credit"], 0)
        self.assertIs(receipt["negative_eligible"], False)

    def test_full_schema_unknown_not_pass(self):
        self.reject(observe(), "full_schema_unqualified")
        self.reject(observe(dump({**bare(), "func-details": {}})), "func_details_shape_observed_unqualified")

    def test_capture_and_process(self):
        self.reject(observe(stdout_complete=False), "capture_incomplete")
        self.reject(observe(out=b" " * (RAW_LIMIT+1)), "capture_cap")
        self.reject(observe(signal=9, limit="resource"), "process_limited")
        self.reject(observe(exit_code=2), "unexpected_exit")

    def test_json_syntax(self):
        self.reject(observe(out=b"\xff"), "utf8")
        self.reject(observe(out=b"{}{}"), "malformed_json")
        self.reject(observe(out=b'{"verification-results":{"verified":7,"verified":7}}'), "duplicate_key")
        self.reject(observe(out=b'{"verification-results":{"verified":1.0}}'), "numeric_type_unqualified")
        self.reject(observe(out=b'{"verification-results":{"verified":99999999999}}'), "number_bound")
        self.reject(observe(out=b"[" * 25 + b"]" * 25), "json_depth")

    def test_verus_build_info_shape_only(self):
        root = bare()
        del root["verus"]
        self.reject(observe(dump(root)), "verus_metadata_missing")
        self.reject(observe(dump({**bare(), "verus": None})), "verus_shape_unqualified")
        root = bare()
        del root["verus"]["profile"]
        self.reject(observe(dump(root)), "verus_shape_unqualified")
        root = bare()
        root["verus"]["commit"] = 0
        self.reject(observe(dump(root)), "verus_shape_unqualified")
        root = bare()
        root["verus"]["synthetic_private_key"] = "synthetic_private_value"
        r = observe(dump(root))
        self.reject(r, "unknown_verus_field")
        self.assertNotIn("synthetic_private", json.dumps(r))
        root = bare()
        root["verus"]["platform"] = []
        self.reject(observe(dump(root)), "verus_shape_unqualified")
        root = bare()
        del root["verus"]["platform"]["arch"]
        self.reject(observe(dump(root)), "platform_shape_unqualified")
        root = bare()
        root["verus"]["platform"]["os"] = False
        self.reject(observe(dump(root)), "platform_shape_unqualified")
        root = bare()
        root["verus"]["platform"]["synthetic_private_key"] = "synthetic_private_value"
        r = observe(dump(root))
        self.reject(r, "unknown_platform_field")
        self.assertNotIn("synthetic_private", json.dumps(r))
        # Exact known field types do not qualify the full stream.
        r = observe()
        self.reject(r, "full_schema_unqualified")
        self.assertNotIn("synthetic_", json.dumps(r))

    def test_func_details_shape_only(self):
        def value(a=None, b=None):
            return {"obligation_proof_notes": [] if a is None else a,
                    "failed_proof_notes": [] if b is None else b}
        def with_details(details):
            return observe(dump({**bare(), "func-details": details}))
        self.reject(with_details(None), "func_details_shape_unqualified")
        self.reject(with_details([]), "func_details_shape_unqualified")
        self.reject(with_details({"synthetic_fn": {"obligation_proof_notes": []}}),
                    "func_details_value_shape_unqualified")
        r = with_details({"synthetic_fn": {**value(), "synthetic_unknown_key": "synthetic_untrusted"}})
        self.reject(r, "unknown_func_details_field")
        self.assertNotIn("synthetic_", json.dumps(r))
        self.reject(with_details({"synthetic_fn": value(a="synthetic_note")}),
                    "func_details_value_shape_unqualified")
        self.reject(with_details({"synthetic_fn": value(a=[0])}), "func_note_type_unqualified")
        self.reject(with_details({"synthetic_fn": value(a=["synthetic_note", "synthetic_note"])}),
                    "func_note_duplicate_unqualified")
        self.reject(with_details({f"synthetic_{i}": value() for i in range(MAX_FUNC_DETAILS+1)}),
                    "func_details_cap")
        self.reject(with_details({"synthetic_fn": value(a=[str(i) for i in range(MAX_FUNC_NOTES+1)])}),
                    "func_notes_cap")
        r = with_details({"synthetic_fn": value(a=["synthetic_a"], b=["synthetic_b"]),
                          "synthetic_other_fn": value(a=["synthetic_c", "synthetic_d"])})
        self.reject(r, "func_details_shape_observed_unqualified")
        self.assertEqual(r["func_details_shape"],
            {"entries": 2, "observed_entries": 2, "exact_value_shapes": 2,
             "unknown_fields": 0, "note_counts": [3, 1], "scan_complete": True})
        self.assertNotIn("synthetic_", json.dumps(r))

    def test_summary(self):
        self.reject(observe(dump({**bare(), "unqualified_extra": "synthetic"})), "unknown_stdout_field")
        self.reject(observe(dump({**bare(), "times-ms": 5})), "timing_schema_unqualified")
        self.reject(observe(dump(bare(unqualified_extra=True))), "unknown_summary_field")
        self.reject(observe(dump(bare(verified=True))), "summary_shape_unqualified")
        self.reject(observe(dump(bare(verified=6))), "summary_count")
        self.reject(observe(dump(bare(**{"is-verifying-entire-crate": False}))), "partial_crate")
        self.reject(observe(dump(bare(**{"encountered-vir-error": True}))), "vir_error")
        self.reject(observe(dump(bare(success=False))), "positive_status_conflict")
        self.reject(observe(dump(bare(**{"encountered-error": True}))), "positive_status_conflict")

    def test_stderr(self):
        self.reject(observe(err=b"{}"), "stderr_framing")
        self.reject(observe(err=b"\n"), "stderr_framing")
        self.reject(observe(err=b"not JSON\n"), "malformed_json")
        self.reject(observe(err=dump(diagnostic(unqualified_extra=1))+b"\n"), "unknown_diagnostic_field")
        self.reject(observe(err=dump(diagnostic("unqualified-level"))+b"\n"), "unknown_level")
        self.reject(observe(err=dump(diagnostic("warning"))+b"\n"), "warning_level")
        self.reject(observe(err=dump(diagnostic(children=[diagnostic("warning", child=True)]))+b"\n"), "warning_level")
        self.reject(observe(err=dump(diagnostic("note"))+b"\n"), "positive_diagnostic_unqualified")
        self.reject(observe(err=(dump(diagnostic())+b"\n")*33), "diagnostic_cap")

    def test_source_manifest_and_span(self):
        self.reject(observe(source_map={"not-exported": (1, b"wrong")}), "source_manifest")
        span = {"file_name": "synthetic_unknown_path", "line_start": 1, "line_end": 1,
                "column_start": 1, "column_end": 2, "byte_start": 0, "byte_end": 1,
                "is_primary": True, "label": None, "text": [],
                "suggested_replacement": None, "suggestion_applicability": None, "expansion": None}
        r = observe(err=dump(diagnostic(spans=[span]))+b"\n")
        self.reject(r, "unknown_source")
        self.assertNotIn("synthetic_unknown_path", json.dumps(r))
        self.assertNotIn("synthetic public placeholder", json.dumps(r))

    def test_negative_unqualified(self):
        opts = dict(stdout_complete=True, stderr_complete=True, exit_code=1,
                    signal=None, limit="none", source_map={})
        out = dump(bare(errors=11, success=False))
        self.reject(qualify("negative", out, b"", **opts), "negative_diagnostics_missing")
        self.reject(qualify("negative", out, dump(diagnostic())+b"\n", **opts), "diagnostic_count")
        self.reject(qualify("negative", out, (dump(diagnostic())+b"\n")*12, **opts), "diagnostic_count")
        # This is a rejection-only artificial inventory, not expected Verus output.
        self.reject(qualify("negative", out, (dump(diagnostic())+b"\n")*11, **opts),
                    "negative_diagnostic_schema_unqualified")

    def test_official_top_and_child_diagnostic_shapes(self):
        def obs(d):
            return observe(err=dump(d)+b"\n")
        self.reject(obs(diagnostic(child=True)), "diagnostic_message_type_unqualified")
        self.reject(obs(diagnostic(**{"$message_type": "artifact"})), "diagnostic_message_type_unqualified")
        self.reject(obs(diagnostic(**{"$message_type": True})), "diagnostic_message_type_unqualified")
        self.reject(obs(diagnostic(children=[diagnostic("note")])), "unknown_diagnostic_field")
        self.reject(obs(diagnostic(children=[diagnostic("note", child=True)])), "positive_diagnostic_unqualified")
        d = diagnostic()
        del d["rendered"]
        self.reject(obs(d), "diagnostic_shape_unqualified")
        self.reject(obs(diagnostic(code={"code": "synthetic_code"})), "diagnostic_code_shape_unqualified")
        self.reject(obs(diagnostic(code={"code": 7, "explanation": None})), "diagnostic_code_shape_unqualified")
        r = obs(diagnostic(code={"code": "synthetic_code", "explanation": None,
                                 "synthetic_unknown": "synthetic_payload"}))
        self.reject(r, "unknown_diagnostic_code_field")
        self.assertNotIn("synthetic_", json.dumps(r))
        r = obs(diagnostic(code={"code": "synthetic_code", "explanation": "synthetic_payload"}))
        self.reject(r, "positive_diagnostic_unqualified")
        self.assertNotIn("synthetic_", json.dumps(r))

    def test_official_span_option_shapes(self):
        span = {"file_name": "synthetic_unknown_path", "line_start": 1, "line_end": 1,
                "column_start": 1, "column_end": 2, "byte_start": 0, "byte_end": 1,
                "is_primary": True, "label": None, "text": [],
                "suggested_replacement": None, "suggestion_applicability": None, "expansion": None}
        def obs(s):
            return observe(err=dump(diagnostic(spans=[s]))+b"\n")
        s = dict(span); del s["expansion"]
        self.reject(obs(s), "span_shape_unqualified")
        self.reject(obs({**span, "suggested_replacement": True}), "span_shape_unqualified")
        self.reject(obs({**span, "suggestion_applicability": "synthetic_unknown"}), "suggestion_applicability_unqualified")
        r = obs({**span, "suggested_replacement": "synthetic_replacement", "suggestion_applicability": "MachineApplicable"})
        self.reject(r, "span_suggestion_unqualified")
        self.assertNotIn("synthetic_", json.dumps(r))
        self.reject(obs({**span, "expansion": []}), "span_shape_unqualified")
        self.reject(obs({**span, "expansion": {"span": {}, "macro_decl_name": "synthetic_macro"}}),
                    "macro_expansion_shape_unqualified")
        e = {"span": {}, "macro_decl_name": "synthetic_macro", "def_site_span": {},
             "synthetic_unknown": "synthetic_payload"}
        r = obs({**span, "expansion": e})
        self.reject(r, "unknown_macro_expansion_field")
        self.assertNotIn("synthetic_", json.dumps(r))
        r = obs({**span, "expansion": {"span": {}, "macro_decl_name": "synthetic_macro", "def_site_span": {}}})
        self.reject(r, "span_expansion_unqualified")
        self.assertNotIn("synthetic_", json.dumps(r))
        self.reject(obs(span), "unknown_source")

    def test_single_negative_shape_only(self):
        # Exact synthetic source identity and hypothetical source geometry; no Verus run.
        data = "//! Diagnostic-only false mathematical fixture observation; no proof acceptance.\n#[path=\"wasm_six_call_fixture_math.rs\"]\nmod wasm_six_call_fixture_math;\nuse wasm_six_call_fixture_math::*;\nuse vstd::prelude::*;\nverus! {\nproof fn incorrect_fixture_single_clock_fuel()\n    ensures fixture_witness().mock.clock.frame.fuel==15,\n{lemma_fixture_witness();}\n}\n".encode("ascii")
        source_name = "wasm_six_call_fixture_math_single_negative.rs"
        opts = dict(stdout_complete=True, stderr_complete=True, exit_code=1,
                    signal=None, limit="none", source_map={source_name: (3, data)})
        root = {**bare(errors=1, success=False, **{"encountered-error": True}), "func-details": {}}
        def single(err=b"", obj=None):
            return qualify("negative_single", dump(root if obj is None else obj), err, **opts)
        self.reject(single(), "negative_diagnostics_missing")
        self.reject(single(obj={**bare(errors=1, success=True), "func-details": {}}),
                    "negative_single_status_conflict")
        self.reject(single(obj={**bare(errors=11, success=False), "func-details": {}}),
                    "summary_count")
        self.reject(single(obj=bare(errors=1, success=False, **{"encountered-error": True})), "func_details_missing")
        self.reject(single(obj={**bare(errors=1, success=False), "func-details": {}}),
                    "negative_single_status_conflict")
        self.reject(single(dump(diagnostic())+b"\n"), "negative_single_primary_unqualified")
        line = data.splitlines()[7].decode("ascii")
        expr = "fixture_witness().mock.clock.frame.fuel==15"
        start = data.index(expr.encode("ascii"))
        end = start+len(expr)
        col = line.index(expr)+1
        span = {"file_name": source_name, "line_start": 8, "line_end": 8,
                "column_start": col, "column_end": col+len(expr),
                "byte_start": start, "byte_end": end, "is_primary": True,
                "label": None, "text": [{"text": line, "highlight_start": col,
                                         "highlight_end": col+len(expr)}],
                "suggested_replacement": None, "suggestion_applicability": None, "expansion": None}
        r = single(dump(diagnostic(spans=[span]))+b"\n")
        self.reject(r, "negative_single_category_unqualified")
        self.assertEqual(r["single_primary_shape"],
                         {"target_count": 1, "other_count": 0, "all_scanned": True})
        self.assertNotIn(source_name, json.dumps(r))
        self.assertNotIn(expr, json.dumps(r))
        wrong = {**span, "is_primary": False}
        self.reject(single(dump(diagnostic(spans=[wrong]))+b"\n"),
                    "negative_single_primary_unqualified")
        self.reject(single(dump(diagnostic(spans=[span,span]))+b"\n"),
                    "negative_single_primary_unqualified")
        self.reject(single((dump(diagnostic(spans=[span]))+b"\n")*2), "negative_single_primary_unqualified")
        # Exact public literals and prior pinned structural coordinates, synthetic only.
        primary = {**span, "label": "failed this postcondition"}
        secondary_line = data.splitlines()[6].decode("ascii")
        # Prior pinned non-primary span covers 'fn incorrect_fixture_single_clock_fuel()' from col7.
        secondary_start = 225
        secondary_end = 265
        self.assertEqual(data[secondary_start:secondary_end].decode("ascii"), secondary_line[6:46])
        secondary = {**span, "is_primary": False, "line_start": 7, "line_end": 7,
                     "column_start": 7, "column_end": 47, "byte_start": secondary_start,
                     "byte_end": secondary_end, "label": "at the end of the function body",
                     "text": [{"text": secondary_line, "highlight_start": 7, "highlight_end": 47}]}
        first = diagnostic(message="postcondition not satisfied", rendered="synthetic_rendered", spans=[secondary,primary])
        terminal = diagnostic(message="aborting due to 1 previous error", rendered="synthetic_rendered")
        def pair(a, b):
            return dump(a)+b"\n"+dump(b)+b"\n"
        r = single(pair(first,terminal))
        self.reject(r, "negative_single_known_category_shape_observed_unqualified")
        self.assertEqual(r["category_observation"], {"one_exact_postcondition_candidate": True,
            "one_exact_terminal_count_record": True, "solver_errors": 1, "top_error_level_records": 2})
        self.assertNotIn("synthetic_", json.dumps(r))
        self.reject(single(dump(first)+b"\n"), "negative_single_category_unqualified")
        self.reject(single(pair(first,{**terminal,"message":"unrelated unspanned error"})), "negative_single_category_unqualified")
        self.reject(single(pair(first,{**terminal,"message":"aborting due to 1 previous error; 1 warning emitted"})), "negative_single_category_unqualified")
        self.reject(single(pair(first,{**terminal,"message":"prefix aborting due to 1 previous error"})), "negative_single_category_unqualified")
        self.reject(single(pair(first,{**terminal,"message":"aborting due to 2 previous errors"})), "negative_single_category_unqualified")
        self.reject(single(pair(terminal,first)), "negative_single_category_unqualified")
        self.reject(single(pair(first,terminal)+dump(terminal)+b"\n"), "diagnostic_count")
        self.reject(single(pair({**first,"message":"different proof error"},terminal)), "negative_single_category_unqualified")
        wrong_label = {**primary,"label":"different post label"}
        self.reject(single(pair({**first,"spans":[secondary,wrong_label]},terminal)), "negative_single_category_unqualified")
        self.reject(single(pair({**first,"spans":[{**secondary,"label":"different secondary"},primary]},terminal)),
                    "negative_single_category_unqualified")
        self.reject(single(pair(first,{**terminal,"code":{"code":"synthetic_other","explanation":None}})),
                    "negative_single_category_unqualified")
        self.reject(single(pair(first,{**terminal,"children":[diagnostic("note",child=True)]})),
                    "negative_single_category_unqualified")
        self.reject(single(pair(first,{**terminal,"spans":[secondary]})), "negative_single_category_unqualified")
        self.reject(single(pair(first,diagnostic("warning"))), "warning_level")

    def test_no_payload_export_and_size(self):
        r = observe(err=dump(diagnostic(message="synthetic untrusted content",
                                       rendered="synthetic untrusted rendering"))+b"\n")
        self.reject(r, "positive_diagnostic_unqualified")
        body = json.dumps(r, sort_keys=True, separators=(",", ":"))
        self.assertNotIn("synthetic untrusted", body)
        self.assertLessEqual(len(body), META_LIMIT)

    def test_metadata_cap(self):
        # Pure internal structural data only; no producer mock or changed caps.
        body = {"kind": "format_qualification_only", "proof_credit": 0,
                "negative_eligible": False, "status": "stopped",
                "reason": "synthetic_stop", "diags": [0] * META_LIMIT}
        r = bounded_receipt(body)
        self.reject(r, "metadata_cap")
        self.assertLessEqual(len(json.dumps(r, sort_keys=True, separators=(",", ":"))), META_LIMIT)
