"""Synthetic receipt controls only: generated Rust execution is external."""
import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location('spec_receipt', Path(__file__).with_name('spec-receipt.py'))
receipt = importlib.util.module_from_spec(spec)
spec.loader.exec_module(receipt)
names = [f'spec/{i}' for i in range(330)]
rows = [f'{name}: 0 invocations, 0 negative cases, 0 unsupported directives' for name in names]
rows[0] = f'{names[0]}: 60160 invocations, 6397 negative cases, 0 unsupported directives'
total = 'Passed 330 scripts, 60160 invocations and 6397 negative cases'
success = 'test result: ok. 1 passed; 0 failed; 0 ignored;'
log = '\n'.join([*rows, total, success])


class TestReceipt(unittest.TestCase):
    def test_complete(self):
        doc = receipt.parse(log, 0, names)
        self.assertEqual((doc['scripts'], doc['invocations'], doc['negative']), receipt.MINIMUM)

    def test_incomplete_duplicate_and_unknown(self):
        for bad in [log.replace(rows[0]+'\n', ''), log+'\n'+rows[1],
                    log.replace(names[0]+':', 'unknown:'),
                    log.replace(total, ''), log.replace(success, '')]:
            with self.assertRaises(ValueError):
                receipt.parse(bad, 0, names)

    def test_wrong_totals_and_unsupported_or_exit(self):
        for bad in [log.replace(total, total.replace('60160','60161')),
                    log.replace(rows[0], rows[0].replace('60160','60159')),
                    log.replace(rows[1],rows[1].replace('0 unsupported','1 unsupported'))]:
            with self.assertRaises(ValueError):
                receipt.parse(bad, 0, names)
        with self.assertRaises(ValueError):
            receipt.parse(log, 1, names)


if __name__ == '__main__':
    unittest.main()
