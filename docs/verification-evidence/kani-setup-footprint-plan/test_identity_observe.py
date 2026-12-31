import unittest
from identity_observe import parse,accepted,EXPECTED_COMPONENTS
class Tests(unittest.TestCase):
    def test_profile_official_formats_and_wrong(self):
        for x in ('minimal','The profile is set to \'minimal\'','The profile is set to \'minimal\'.'):
            self.assertEqual(parse('profile',x),'minimal')
        self.assertIsNone(parse('profile','/secret/path'))
        self.assertFalse(accepted({'exit':0,'value':parse('profile','default')},'minimal'))
    def test_exact_versions_and_no_arbitrary_payload(self):
        beta='rustc 1.102.0-beta.1 (0330530c0 2026-12-21)';self.assertEqual(parse('rust-version',beta),beta)
        self.assertIsNone(parse('rust-version',beta+' /secret/path'))
        self.assertEqual(parse('kani-version','Kani Rust Verifier 0.69.0 (standalone)\nCBMC 6.11.0'),'Kani Rust Verifier 0.69.0 (standalone)\nCBMC 6.11.0')
    def test_exact_three_or_unknown_extra_reject(self):
        expected={'known':EXPECTED_COMPONENTS,'unknown_count':0};raw='\n'.join(EXPECTED_COMPONENTS)
        self.assertTrue(accepted({'exit':0,'value':parse('components',raw)},expected))
        for extra in ('rust-docs-x86_64-unknown-linux-gnu','clippy-x86_64-unknown-linux-gnu','/private/token',EXPECTED_COMPONENTS[0]):self.assertFalse(accepted({'exit':0,'value':parse('components',raw+'\n'+extra)},expected))
        self.assertFalse(accepted({'exit':0,'value':parse('components','\n'.join(EXPECTED_COMPONENTS[:-1]))},expected))
    def test_bad_exit_never_accepts(self):
        self.assertFalse(accepted({'exit':1,'value':'minimal'},'minimal'));self.assertFalse(accepted({'exit':None,'value':'minimal'},'minimal'))
if __name__=='__main__':unittest.main()
