"""Synthetic receipt-gate checks, not new proof executions."""
import copy,json,unittest
from verify_typed_bitcount_demo import HERE,validate_controls
class Trial(unittest.TestCase):
    def setUp(self):
        prior=json.loads((HERE/'typed_bitcount_initial_evidence.json').read_text());self.u=prior['unsupported']['receipt'];self.p=prior['preparation']['receipt'];self.v=prior['proof']
    def test_receipt(self):validate_controls(self.u,self.p,self.v)
    def test_bad(self):
        for which,key,value in [('u','compiler_invoked',True),('p','status','verified_named_typed_bitcount_artifact'),('p','compiler_sha256','x'),('v','binding_negative_controls',[]),('v','source_artifacts',{})]:
            u,p,v=map(copy.deepcopy,(self.u,self.p,self.v));obj={'u':u,'p':p,'v':v}[which];obj[key]=value
            with self.assertRaises(ValueError):validate_controls(u,p,v)
        self.v['dispatchers']['0']['results']['wrong_fuel']['errors']=2
        with self.assertRaises(ValueError):validate_controls(self.u,self.p,self.v)
if __name__=='__main__':unittest.main()
