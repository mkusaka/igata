"""Actual existing pinned identity fixture; malformed variants only in memory."""
import base64,copy,json,pathlib,sys,unittest
from identity_gate import validate_materials,check_parsed,PATCH_MAP,PATCH_SHA,sha
CONTROL=pathlib.Path(sys.argv.pop(1)).resolve(strict=True)
M=CONTROL/'docs/performance-data/i32-helper-residual-plan';P=CONTROL/'docs/verification-evidence/i32-helper-residual-8-6-actual-success.json'
PINS=json.loads((M/'source-pins.json').read_text());PRIOR=json.loads(P.read_text());ENCODED=(M/'candidate.patch.b64').read_bytes()
class Tests(unittest.TestCase):
    def test_actual_exact_existing_materials(self):
        pins,decoded=validate_materials(CONTROL);self.assertEqual(pins,PINS);self.assertEqual(sha(decoded),PATCH_SHA);self.assertEqual(pins['patch_sha256'],PATCH_MAP)
    def test_old_map_vs_scalar_assertion_rejected(self):
        self.assertNotEqual(PINS['patch_sha256'],PATCH_SHA)
    def test_missing_candidate_or_negative(self):
        for n in PATCH_MAP:
            p=copy.deepcopy(PINS);p['patch_sha256'].pop(n)
            with self.assertRaisesRegex(ValueError,'exact_patch_map'):check_parsed(p,PRIOR,ENCODED)
    def test_wrong_candidate_or_negative_digest(self):
        for n in PATCH_MAP:
            p=copy.deepcopy(PINS);p['patch_sha256'][n]='0'*64
            with self.assertRaisesRegex(ValueError,'exact_patch_map'):check_parsed(p,PRIOR,ENCODED)
    def test_extra_hash_and_scalar(self):
        for value in ({**PATCH_MAP,'extra.patch':'f'*64},PATCH_SHA):
            p=copy.deepcopy(PINS);p['patch_sha256']=value
            with self.assertRaisesRegex(ValueError,'exact_patch_map'):check_parsed(p,PRIOR,ENCODED)
    def test_wrong_candidate_or_baseline(self):
        for k in ('candidate_tree','remote_baseline'):
            p={**PINS,k:'0'*64}
            with self.assertRaisesRegex(ValueError,'exact_candidate_baseline'):check_parsed(p,PRIOR,ENCODED)
    def test_wrong_prior_scope(self):
        for k,v in [('candidate_adopted',True),('ordinary_total',4299),('status','unaccepted')]:
            p={**PRIOR,k:v}
            with self.assertRaisesRegex(ValueError,'exact_prior_accepted_scope'):check_parsed(PINS,p,ENCODED)
    def test_wrong_encoded_candidate(self):
        with self.assertRaisesRegex(ValueError,'decoded_candidate_patch_sha'):check_parsed(PINS,PRIOR,base64.b64encode(b'other patch'))
if __name__=='__main__':unittest.main()
