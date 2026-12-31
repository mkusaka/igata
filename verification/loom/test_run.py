#!/usr/bin/env python3
"""Strict Loom result parser and extraction guards."""
import unittest
from run import parse_results,expected_extraction,HERE,ROOT

GOOD="""running 3 tests
test model::deliberate_wrong_count_rejected - should panic ...
thread 'model::deliberate_wrong_count_rejected' panicked at src/lib.rs:92:13:
assertion `left == right` failed: notification count mismatch
  left: 0
 right: 1
ok
test model::notification_selects_requested_count_and_address ... ok
test model::registered_waiter_not_lost_between_check_and_wait ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
"""
class StrictLoom(unittest.TestCase):
    def test_correct(self):
        self.assertEqual(parse_results(0,GOOD)["negative_expected_rejection"],1)
    def test_false_success(self):
        for raw,exit_code in [(GOOD,1),(GOOD.replace("notification count mismatch","irrelevant panic"),0),
            (GOOD.replace("left: 0","left: 1"),0),(GOOD.replace("3 passed","2 passed"),0),
            (GOOD.replace("registered_waiter_not_lost_between_check_and_wait","wrong_name"),0),
            (GOOD.replace("right: 1","right: 0"),0),(GOOD.replace("0 ignored","1 ignored"),0),
            (GOOD.replace(" ... ok"," ... FAILED",1),0)]:
            with self.subTest(exit=exit_code,raw=raw),self.assertRaises(ValueError):parse_results(exit_code,raw)
    def test_exact_actual_extraction(self):
        actual,combined=expected_extraction((ROOT/"src/threads.rs").read_text())
        self.assertIn(actual,combined)
        self.assertIn("queue.len().min(0)",combined)
        self.assertEqual(combined.count("impl Shared"),2)
        for altered in [actual.replace("fn notify(","fn other("),actual.replace("queue.len().min(count as u32 as usize)","queue.len()"),actual[:-1]]:
            with self.assertRaises(ValueError):expected_extraction(altered)
if __name__=="__main__":unittest.main()
