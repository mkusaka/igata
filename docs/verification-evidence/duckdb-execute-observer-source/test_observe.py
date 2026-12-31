import unittest,json
from observe import CASES,observe

def sample(profile='tiny'):
    names=sorted(CASES[profile]);return (f'running {len(names)} tests\n'+''.join(f'test {n} ... ok\n' for n in names)+f'test result: ok. {len(names)} passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n').encode()

def facts(**change):
    x=dict(build_verified=True,binary_identity='verified',binary_sha256='a'*64,binary_bytes=123,format_verified=True,launch_attempted=True,launch_error=None,child_exit=0,child_signal=None,guard='none',wrapper_exit=0,oracle_verified=True);x.update(change);return x

class ObserverTests(unittest.TestCase):
    def test_two_exact_profiles(self):
        for p in CASES:self.assertTrue(observe(p,facts(),sample(p))['accepted'])
    def test_scope_identity_launch_separate(self):
        base=dict(launch_attempted=False,child_exit=None,wrapper_exit=1,oracle_verified=False)
        for change,expected in [(dict(build_verified=False),'build_receipt_unverified'),(dict(binary_identity='changed'),'prelaunch_binary_identity_unverified'),(dict(format_verified=False),'prelaunch_binary_identity_unverified'),(dict(binary_sha256=None),'prelaunch_binary_identity_unverified'),({},'launch_not_observed')]:
            self.assertEqual(observe('tiny',facts(**(base|change)),None)['classification'],expected)
    def test_spawn_vs_child_return_vs_oracle(self):
        cases=[(dict(launch_error='missing_file',child_exit=None),'spawn_error'),(dict(child_exit=7),'child_nonzero_exit'),(dict(child_exit=None,child_signal=11),'child_signal'),(dict(child_exit=None),'child_return_unobserved'),(dict(oracle_verified=False),'child_zero_oracle_unaccepted'),(dict(wrapper_exit=1),'wrapper_result_unaccepted'),(dict(guard='timeout'),'outer_resource_or_observation_rejection')]
        for change,expected in cases:self.assertEqual(observe('tiny',facts(**change),sample())['classification'],expected)
    def test_zero_child_does_not_waive_oracle(self):
        good=sample();first=next(x for x in good.splitlines() if x.startswith(b'test '))
        for raw in (None,b'',good.replace(first+b'\n',b'',1),good+first+b'\n',good.replace(b'0 filtered',b'1 filtered'),good.replace(b'8 passed',b'7 passed'),good.replace(b'... ok',b'... FAILED',1),good.replace(first,b'test /private/secret ... ok'),good+b'\xff'):
            x=observe('tiny',facts(),raw);self.assertEqual(x['classification'],'child_zero_oracle_unaccepted');self.assertNotIn('/private/secret',json.dumps(x))
    def test_duplicate_or_wrong_profile(self):
        self.assertFalse(observe('official',facts(),sample('tiny'))['accepted']);self.assertFalse(observe('tiny',facts(),sample()+sample())['accepted'])
    def test_guard_unknown_and_bad_data(self):
        for change in [dict(guard='unknown'),dict(binary_identity='unknown'),dict(oracle_verified=None)]:self.assertFalse(observe('tiny',facts(**change),sample())['accepted'])
        self.assertFalse(observe('tiny',facts(),b'x'*(1024*1024+1))['accepted'])
    def test_impossible_facts_fail_closed(self):
        for change in [dict(binary_sha256='/private/path'),dict(child_exit=-1),dict(child_signal=11),dict(launch_attempted=False),dict(launch_error='arbitrary /secret'),dict(launch_error='missing_file')]:
            with self.assertRaises(ValueError):observe('tiny',facts(**change),sample())
        x=facts();x['secret_path']='/private/path'
        with self.assertRaises(ValueError):observe('tiny',x,sample())
    def test_marker_only_no_path_payload(self):
        raw=b"thread 'test' panicked at /home/private/file: assertion failed\nlinear memory mismatch at byte 4: 3 != 8"
        s=json.dumps(observe('official',facts(child_exit=1,oracle_verified=False),raw));self.assertNotIn('/home/private',s);self.assertNotIn('3 != 8',s);self.assertIn('memory_mismatch',s)

if __name__=='__main__':unittest.main()
