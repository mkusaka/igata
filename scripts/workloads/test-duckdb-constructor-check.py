#!/usr/bin/env python3
import importlib.util
from pathlib import Path
import tempfile
import unittest
import sys
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location('check', Path(__file__).with_name('duckdb-constructor-check.py'))
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)


class TestDiagnostic(unittest.TestCase):
    def test_requires_exact_test_executable_inside_target(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp); target = root / 'target'; target.mkdir()
            binary = target / 'test'; binary.touch()
            outside = root / 'other'; outside.touch()
            def artifact(path, name='duckdb-constructors', kind='test'):
                return {'reason':'compiler-artifact','target':{'name':name,'kind':[kind]},'executable':str(path)}
            self.assertEqual(check.test_executable([artifact(outside,'different'), artifact(binary)], target, 'duckdb-constructors'), binary)
            for values in [[], [artifact(outside)], [artifact(binary, kind='bin')]]:
                with self.assertRaises(ValueError): check.test_executable(values, target, 'duckdb-constructors')
            other = target / 'other'; other.touch()
            with self.assertRaises(ValueError): check.test_executable([artifact(binary), artifact(other)], target, 'duckdb-constructors')

    def test_long_link_note_keeps_real_tail(self):
        # Synthetic diagnostic only: proves the parser does not lose the
        # trailing linker explanation after thousands of input paths.
        head = 'error: linking failed\nnote: cc '
        tail = '\nnote: synthetic linker-specific tail marker\n'
        message = head + ('fake-archive-path.rlib ' * 3000) + tail
        excerpt = check.compact_diagnostic(message)
        self.assertTrue(excerpt.startswith(head))
        self.assertTrue(excerpt.endswith(tail))
        self.assertIn('omitted middle', excerpt)
        self.assertLess(len(excerpt), len(message))
        self.assertEqual(check.compact_diagnostic('small diagnostic'), 'small diagnostic')

    def test_explicit_mold_flags_keep_the_linker_and_reject_conflicts(self):
        env = {}
        flags = check.single_threaded_mold_flags(env)
        self.assertEqual(flags, ['-C', 'link-arg=-fuse-ld=mold', '-C', 'link-arg=-Wl,--thread-count=1'])
        self.assertEqual(env['CARGO_ENCODED_RUSTFLAGS'].split('\x1f'), flags)
        for conflict in ('RUSTFLAGS', 'CARGO_ENCODED_RUSTFLAGS'):
            with self.assertRaises(ValueError):
                check.single_threaded_mold_flags({conflict: '-C something-else'})

    def test_large_code_model_is_explicit_and_conflicts_rejected(self):
        env = {}
        flags = check.single_threaded_mold_flags(env, True)
        self.assertEqual(flags, ['-C','link-arg=-fuse-ld=mold','-C','link-arg=-Wl,--thread-count=1',
                                 '-C','code-model=large'])
        self.assertEqual(env['CARGO_ENCODED_RUSTFLAGS'].split('\x1f'),flags)
        for conflict in ('RUSTFLAGS','CARGO_ENCODED_RUSTFLAGS'):
            with self.assertRaises(ValueError):
                check.single_threaded_mold_flags({conflict:'-C code-model=small'}, True)

    def test_required_constructor_case_cannot_be_skipped(self):
        name = 'constructors_match_the_official_worker'
        summary = 'test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.1s\n'
        self.assertTrue(check.successful_test(f'test {name} ... ok\n'+summary, name, 7))
        for log in [summary, f'test {name} ... ignored\n'+summary, f'test {name} ... ok\n'+summary.replace('7 passed', '6 passed'), f'test {name} ... ok\n'+summary.replace('0 failed', '1 failed')]:
            self.assertFalse(check.successful_test(log,name,7))


if __name__ == '__main__':
    unittest.main()
