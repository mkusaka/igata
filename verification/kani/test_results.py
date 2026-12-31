#!/usr/bin/env python3
"""Fail-closed result parser tests using synthetic logs, not proof evidence."""
import unittest
from run import require_result

def block(number, status, desc):
    return f'Check {number}: h.assertion.{number}\n  - Status: {status}\n  - Description: "{desc}"\n'

def log(properties, succeeded):
    return ("RESULTS:\n" + "".join(block(i + 1, *p) for i, p in enumerate(properties))
            + "SUMMARY:\nVERIFICATION:- " + ("SUCCESSFUL" if succeeded else "FAILED") + "\n")

class ResultGate(unittest.TestCase):
    def test_expected_results(self):
        props = [("SUCCESS", "target"), ("SATISFIED", "cover")]
        self.assertEqual(require_result(0, log(props, True), ("target",), None, 1)["covers_satisfied"], 1)
        props[0] = ("FAILURE", "target")
        self.assertEqual(len(require_result(1, log(props, False), ("target",), "target", 1)["failures"]), 1)

    def test_wrong_failures_rejected(self):
        for code, props in (
            (1, [("FAILURE", "different")]),
            (1, [("FAILURE", "target"), ("FAILURE", "unwinding assertion")]),
            (2, [("FAILURE", "target")]),
            (1, [("FAILURE", "target"), ("UNDETERMINED", "unsupported")]),
        ):
            with self.subTest(code=code, props=props), self.assertRaises(RuntimeError):
                require_result(code, log(props, False), ("target",), "target", 0)

    def test_incomplete_success_rejected(self):
        for props, covers in (
            ([("UNREACHABLE", "target")], 0),
            ([("SUCCESS", "other")], 0),
            ([("SUCCESS", "target"), ("UNSATISFIABLE", "cover")], 1),
            ([("SUCCESS", "target")], 1),
            ([], 0),
        ):
            with self.subTest(props=props, covers=covers), self.assertRaises(RuntimeError):
                require_result(0, log(props, True), ("target",), None, covers)

if __name__ == "__main__":
    unittest.main()
