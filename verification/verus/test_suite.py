#!/usr/bin/env python3
"""Synthetic result-parser controls; no solver/ordinary success implied."""
import sys
import unittest
from pathlib import Path
sys.dont_write_bytecode = True
from run_suite import MIN_SOURCE_OBLIGATIONS, VERIFICATION, checked_summary

SOURCE = VERIFICATION / 'wasm_semantics_negative.rs'
TEXT = SOURCE.read_text()
LINE = next(i for i, line in enumerate(TEXT.splitlines(), start=1) if 'ensures wasm_chain' in line)


def positive(verified=MIN_SOURCE_OBLIGATIONS):
    return f'verification results:: {verified} verified, 0 errors\n'


def negative(path=SOURCE, line=LINE, category='postcondition not satisfied', count=1):
    return (f'error: {category}\n --> {path}:{line}:13\n  |\n  | failed this postcondition\n'
            f'\nverification results:: {MIN_SOURCE_OBLIGATIONS} verified, {count} errors\n'
            'error: aborting due to 1 previous error\n')


class Checks(unittest.TestCase):
    def test_positive_requires_complete_summary(self):
        self.assertEqual(checked_summary(0, positive(), SOURCE, TEXT)['errors'], 0)
        for code, log in [(1, positive()), (None, positive()), (0, positive(MIN_SOURCE_OBLIGATIONS-1)),
                          (0, positive()+positive()), (0, 'timeout')]:
            with self.assertRaises(ValueError): checked_summary(code, log, SOURCE, TEXT)

    def test_exact_negative_location(self):
        got = checked_summary(1, negative(), SOURCE, TEXT, True)
        self.assertEqual(got['expected_rejections'], ['incorrect_add_one_lowering'])
        for code, log in [(0, negative()), (1, negative(SOURCE.with_name('wasm_semantics.rs'))),
                          (1, negative(line=1)), (1, negative(category='assertion failed')),
                          (1, negative(count=2)), (None, negative()),
                          (1, negative().replace('failed this postcondition', 'wrong failure'))]:
            with self.assertRaises(ValueError): checked_summary(code, log, SOURCE, TEXT, True)

    def test_all_expected_functions_must_reject(self):
        source = 'proof fn incorrect_a()\n    ensures false,\n{ }\nproof fn incorrect_b()\n    ensures false,\n{ }\n'
        log = f'error: postcondition not satisfied\n --> {SOURCE}:2:1\nfailed this postcondition\n'
        duplicated = log + log + f'verification results:: {MIN_SOURCE_OBLIGATIONS} verified, 2 errors\n'
        with self.assertRaises(ValueError): checked_summary(1, duplicated, SOURCE, source, True)
        distinct = log + log.replace(':2:1', ':5:1') + f'verification results:: {MIN_SOURCE_OBLIGATIONS} verified, 2 errors\n'
        self.assertEqual(checked_summary(1, distinct, SOURCE, source, True)['expected_rejections'], ['incorrect_a', 'incorrect_b'])


if __name__ == '__main__':
    unittest.main()
