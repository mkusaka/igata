"""Synthetic receipt controls; not a new solver invocation."""
import copy
import json
import unittest
from verify_typed_float_demo import HERE, validate_controls

class Trial(unittest.TestCase):
    def setUp(self):
        prior=json.loads((HERE/'typed_float_initial_evidence.json').read_text())
        self.v=prior['proof']
        self.u=prior['unsupported']['receipt']
        self.p=copy.deepcopy(self.v)
        self.p['status']='prepared_not_verified'
        for row in self.p['dispatchers'].values(): row['results']={}
    def test_receipt(self):
        validate_controls(self.u,self.p,self.v)
    def test_bad(self):
        for obj,key,value in [(self.u,'compiler_invoked',True),(self.p,'status','verified_named_typed_float_reinterpret_artifact'),
                              (self.p,'compiler_sha256','x'),(self.v,'binding_negative_controls',[])]:
            before=obj[key];obj[key]=value
            with self.assertRaises(ValueError): validate_controls(self.u,self.p,self.v)
            obj[key]=before
        row=self.v['dispatchers']['0']['results']['wrong_fuel'];row['errors']=2
        with self.assertRaises(ValueError): validate_controls(self.u,self.p,self.v)

if __name__=='__main__': unittest.main()
