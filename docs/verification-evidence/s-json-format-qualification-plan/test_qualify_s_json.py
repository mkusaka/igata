"""Synthetic rejection controls only; NOT executed.
The minimal summary and public build-info type-shape subset are deliberately
unqualified, NOT a producer mock or claimed accepted full-stream control.
"""
import json
import unittest
from qualify_s_json import qualify, bounded_receipt, RAW_LIMIT, META_LIMIT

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

def diagnostic(level="error", **kw):
    x = {"level": level, "message": "synthetic public placeholder",
         "code": None, "spans": [], "children": [], "rendered": None}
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
        self.reject(observe(dump({**bare(), "func-details": {}})), "func_details_schema_unqualified")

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
        self.reject(observe(err=dump(diagnostic(children=[diagnostic("warning")]))+b"\n"), "warning_level")
        self.reject(observe(err=dump(diagnostic("note"))+b"\n"), "positive_diagnostic_unqualified")
        self.reject(observe(err=(dump(diagnostic())+b"\n")*33), "diagnostic_cap")

    def test_source_manifest_and_span(self):
        self.reject(observe(source_map={"not-exported": (1, b"wrong")}), "source_manifest")
        span = {"file_name": "synthetic_unknown_path", "line_start": 1, "line_end": 1,
                "column_start": 1, "column_end": 2, "byte_start": 0, "byte_end": 1,
                "is_primary": True, "label": None, "text": []}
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
