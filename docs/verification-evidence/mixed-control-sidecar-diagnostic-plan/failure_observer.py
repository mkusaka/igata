"""Failure telemetry only; no imports from the verifier or access to proof artifacts."""
import hashlib
import json
import os
import re
import stat

_EXPORT = frozenset(("Pick", "RepeatUntilZero"))
_CASE = frozenset(("producer", "positive", "wrong_value", "wrong_fuel", "wrong_partial_frame"))
_REASON = frozenset("""
file_type receipt_type_size file_digest guest_type guest_symlink guest_path guest_file
guest_inventory_cap guest_inventory fresh_origin ordinary_manifest_keys source_semantics
source_export_set source_export input_names typed_record branch_constants wide_configuration
actual_binding tick_tail base_overlay underlying_cases underlying_proofs strong_frame_lineage
prior_countdown_overlay exact_frame_overlay frame_negatives frame_proofs branch_proofs
external_pin requested_export artifact_tuple whole_guest proof_inventory bundle_inventory
source_metadata client_crate client_oracle_shape verifier_output_size verifier_encoding
unexpected_diagnostic unexpected_verifier_record timing_source timing_function timing_path
summary_count positive_verdict negative_verdict negative_span solver_input solver_timeout
wrong_refusal_reason missing_refusal baseline_ordinary_tree compiler_provenance
compiler_checkout_pin compiler_checkout_clean original_tree_drift reused_source_artifacts
empty_artifact consumer_source_inventory consumer_build_output ordinary_after stage_inventory
KeyError ValueError TypeError OSError FileNotFoundError PermissionError
ModuleNotFoundError ImportError CalledProcessError TimeoutExpired UnicodeDecodeError
""".split())
_HEX = re.compile(r"[0-9a-f]{64}")
_LIMIT = 8192


def _need(ok):
    if not ok:
        raise ValueError("not_available")


def _hash(value):
    return type(value) is str and _HEX.fullmatch(value) is not None


def _event(line):
    def unique(pairs):
        obj = dict(pairs)
        _need(len(obj) == len(pairs))
        return obj
    obj = json.loads(line.decode("ascii"), object_pairs_hook=unique)
    _need(type(obj) is dict and
          json.dumps(obj, ensure_ascii=True, sort_keys=True, separators=(",", ":")).encode("ascii") == line)
    return obj


def withheld():
    return {"schema": 1, "status": "not_verified", "diagnostic": "substage_unavailable",
            "last_checkpoint": None, "export": None, "case": None, "reason_code": None}


def parse_events(row, raw):
    """Inputs are from one guarded prove-sidecars failure, after its child exited."""
    try:
        _need(type(row) is dict and set(row) == {"exit", "bytes", "raw_sha256"}
              and type(row["exit"]) is int and row["exit"] == 1
              and type(raw) is bytes and type(row["bytes"]) is int
              and 0 < len(raw) == row["bytes"] <= _LIMIT and _hash(row["raw_sha256"])
              and hashlib.sha256(raw).hexdigest() == row["raw_sha256"])
        a, b, end = raw.split(b"\n")
        _need(end == b"")
        a, b = _event(a), _event(b)
        _need(set(a) == {"event", "reason", "stage"} and a["event"] == "CFG_PROOFS_FAILED"
              and set(b) == {"event", "code"} and b["event"] == "CFG_REFUSED"
              and type(a["reason"]) is str and a["reason"] in _REASON and b["code"] == a["reason"])
        x = a["stage"]
        _need(type(x) is dict)
        export = case = None
        if x == {"stage": "inputs"}:
            checkpoint = "input_checks"
        elif set(x) == {"stage", "case"} and x["stage"] == "reconstruct" and x["case"] in _EXPORT:
            checkpoint, export = "reconstruct_entered", x["case"]
        else:
            base = {"stage", "case", "source_sha256"}
            done = base | {"exit", "bytes", "raw_sha256"}
            _need(set(x) in (base, done) and x["stage"] in _EXPORT and
                  x["case"] in _CASE and _hash(x["source_sha256"]))
            export, case = x["stage"], x["case"]
            if set(x) == done:
                _need(type(x["exit"]) is int and -127 <= x["exit"] <= 255 and
                      type(x["bytes"]) is int and 0 <= x["bytes"] <= 131072 and _hash(x["raw_sha256"]))
                checkpoint = "solver_process_returned"
            else:
                checkpoint = "solver_input_recorded"
        return {"schema": 1, "status": "not_verified", "diagnostic": "last_milestone_only",
                "last_checkpoint": checkpoint, "export": export, "case": case, "reason_code": a["reason"]}
    except (ValueError, TypeError, KeyError, RecursionError, OverflowError):
        return withheld()


def observe(scratch, row):
    """Future same-job only. Sole file: guarded stdout. Fixed name, no artifact lookup."""
    try:
        d = os.open(scratch, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        try:
            f = os.open("prove-sidecars.raw", os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=d)
        finally:
            os.close(d)
        try:
            st = os.fstat(f)
            _need(stat.S_ISREG(st.st_mode) and st.st_nlink == 1 and 0 < st.st_size <= _LIMIT)
            raw = os.read(f, st.st_size + 1)
            _need(len(raw) == st.st_size and not os.read(f, 1))
        finally:
            os.close(f)
        return parse_events(row, raw)
    except (ValueError, OSError, TypeError, OverflowError):
        return withheld()
