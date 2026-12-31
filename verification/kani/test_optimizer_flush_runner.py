#!/usr/bin/env python3
"""Synthetic receipt/gate tests only; no Kani model checking is performed."""
from __future__ import annotations

from contextlib import redirect_stdout
import io
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import optimizer_flush as flush


def checked_log(name: str, wrong: bool = False) -> str:
    positive = name == "positive"
    status = "SUCCESS" if positive else "FAILURE"
    properties = [(status, flush.LABEL if not wrong else "unrelated assertion")]
    properties += [("SATISFIED", f"cover {i}") for i in range(5)]
    return ("RESULTS:\n" + "".join(
        f'Check {i}: h.assertion.{i}\n  - Status: {status}\n  - Description: "{description}"\n'
        for i, (status, description) in enumerate(properties, 1))
        + "SUMMARY:\nVERIFICATION:- " + ("SUCCESSFUL" if positive else "FAILED") + "\n")


class ReceiptGate(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="synthetic-flush-gate-")
        self.addCleanup(self.temp.cleanup)
        self.out = Path(self.temp.name)
        self.aggregate = self.out / "optimizer_flush_kani_evidence.json"
        candidates = {}
        # These are synthetic parser fixtures, never actual candidate proofs.
        for variant in flush.VARIANTS:
            candidate = self.out / (variant + ".rs")
            candidate.write_text("synthetic fixture " + variant)
            candidates[candidate.name] = flush.digest(candidate.read_bytes())
        flush.write_json(self.out / "optimizer_flush_generation.json", {
            "status": "prepared_not_verified", "max_pending_entries": 4,
            "kani_unwind": 20, "kani_covers_expected": 5, "candidates": candidates,
        })
        self.started = []
        self.failure = None
        self.timeout = None
        self.unrelated = None
        ver = patch.object(flush.subprocess, "check_output", return_value="kani 0.69.0")
        ver.start()
        self.addCleanup(ver.stop)
        runner = patch.object(flush.subprocess, "run", side_effect=self.simulate)
        runner.start()
        self.addCleanup(runner.stop)
        stdout = redirect_stdout(io.StringIO())
        stdout.__enter__()
        self.addCleanup(stdout.__exit__, None, None, None)

    def simulate(self, command, **kwargs):
        name = Path(command[1]).stem
        self.started.append(name)
        if name == self.timeout:
            kwargs["stdout"].write("synthetic incomplete output\n")
            raise subprocess.TimeoutExpired(command, 360)
        if name == self.failure:
            kwargs["stdout"].write("synthetic runner shutdown\n")
            return subprocess.CompletedProcess(command, 143)
        kwargs["stdout"].write(checked_log(name, name == self.unrelated))
        return subprocess.CompletedProcess(command, 0 if name == "positive" else 1)

    def receipt(self, name):
        return json.loads((self.out / (name + ".kani.json")).read_text())

    def test_separate_cases_and_complete_aggregate(self):
        flush.model_check(self.out, "positive", 4)
        self.assertFalse(self.aggregate.exists())
        self.assertEqual(self.receipt("positive")["status"], "passed_expected_case")
        for name in flush.VARIANTS[1:]:
            flush.model_check(self.out, name, 4)
        aggregate = json.loads(self.aggregate.read_text())
        self.assertEqual(aggregate["max_pending_entries"], 4)
        self.assertEqual(set(aggregate["runs"]), set(flush.VARIANTS))
        self.assertEqual(self.started, list(flush.VARIANTS))

    def test_wrong_bound_cannot_run(self):
        with self.assertRaises(ValueError):
            flush.model_check(self.out, "positive", 16)
        self.assertEqual(self.started, [])

    def test_shutdown_and_timeout_do_not_stop_remaining_cases_or_aggregate(self):
        self.failure = "positive"
        self.timeout = "wrong_reverse"
        with self.assertRaises(RuntimeError):
            flush.model_check(self.out, expected_bound=4)
        self.assertEqual(self.started, list(flush.VARIANTS))
        self.assertEqual(self.receipt("positive")["status"], "unexpected_or_incomplete_not_verified")
        self.assertEqual(self.receipt("wrong_reverse")["status"], "timeout_not_verified")
        self.assertEqual(self.receipt("wrong_failure")["status"], "passed_expected_case")
        self.assertFalse(self.aggregate.exists())

    def test_tampered_previous_log_cannot_aggregate(self):
        flush.model_check(self.out, "positive", 4)
        (self.out / "positive.kani.log").write_text("tampered")
        with self.assertRaises(RuntimeError):
            flush.model_check(self.out, "wrong_reverse", 4)
        self.assertFalse(self.aggregate.exists())

    def test_unrelated_negative_rejection_is_not_a_receipt(self):
        self.unrelated = "wrong_reverse"
        with self.assertRaises(RuntimeError):
            flush.model_check(self.out, self.unrelated, 4)
        self.assertEqual(self.receipt(self.unrelated)["status"], "unexpected_or_incomplete_not_verified")
        self.assertFalse(self.aggregate.exists())


if __name__ == "__main__":
    unittest.main()
