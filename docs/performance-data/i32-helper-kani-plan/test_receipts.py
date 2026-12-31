"""Synthetic strict receipt and raw-result controls, no compiler or Kani launch."""
import importlib.util,json,pathlib,sys,tempfile,unittest
from check_receipts import common, summarize, exact_result, sha, verify_chain, CHAIN
p=pathlib.Path(sys.argv.pop(1));spec=importlib.util.spec_from_file_location('actual_pinned_result_parser',p);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
REV='a'*64; BIN='b'*64

def write(path,data):path.parent.mkdir(parents=True,exist_ok=True);path.write_text(json.dumps(data))
def raw(labels,bad,covers):
    rows=[]
    for n,label in enumerate(labels,1):rows.append(f'Check {n}: fixture\n - Status: {"FAILURE" if label==bad else "SUCCESS"}\n - Description: {label}\n')
    for i in range(covers):rows.append(f'Check {i+len(labels)+1}: fixture\n - Status: SATISFIED\n - Description: cover{i}\n')
    return ''.join(rows)+'SUMMARY:\nVERIFICATION:- '+('FAILED' if bad else 'SUCCESSFUL')+'\n'
def chain_fixture(root):
    candidates={}
    for name in ('positive','wrong_value','wrong_fuel'):
        p=root/(name+'.rs');p.write_text(name);candidates[p.name]=sha(p)
    src={}
    for key,n in [('wat_sha256','chain.wat'),('emitted_part_sha256','guest/src/part0.rs'),('emitted_runtime_sha256','guest/src/runtime.rs'),('emitted_manifest_sha256','guest/Cargo.toml')]:
        p=root/n;p.parent.mkdir(parents=True,exist_ok=True);p.write_text(n);src[key]=sha(p)
    g={'status':'prepared_not_verified','source_revision':REV,'compiler_source_revision':REV,'compiler_sha256':BIN,'candidates':candidates,**src,'actual_leaf_sha256':'c'*64,'actual_dispatch_sha256':'d'*64,'actual_tick_sha256':'e'*64};write(root/'generation.json',g)
    results={}
    for n,labels,bad,covers in CHAIN:
        log=raw(labels,bad,covers);(root/(n+'.log')).write_text(log);results[n]=m.require_result(int(bad is not None),log,labels,bad,covers)
    d={**g,'status':'bounded_model_check_passed','kani_version':'Kani Rust Verifier 0.69.0','runs':results};write(root/'kani_evidence.json',d);return d
class Tests(unittest.TestCase):
    def test_full_synthetic_chain_raw_original_parser(self):
        with tempfile.TemporaryDirectory() as t:
            root=pathlib.Path(t);chain_fixture(root);self.assertEqual(len(verify_chain(root,REV,BIN,m.require_result)['cases']),4)
    def test_wrong_compiler_or_revision(self):
        with tempfile.TemporaryDirectory() as t:
            root=pathlib.Path(t);chain_fixture(root)
            with self.assertRaises(ValueError):verify_chain(root,'c'*64,BIN,m.require_result)
            with self.assertRaises(ValueError):verify_chain(root,REV,'c'*64,m.require_result)
    def test_missing_or_extra_case(self):
        with tempfile.TemporaryDirectory() as t:
            root=pathlib.Path(t);d=chain_fixture(root);d['runs'].pop('wrong_fuel_prove_dispatch');write(root/'kani_evidence.json',d)
            with self.assertRaises(ValueError):verify_chain(root,REV,BIN,m.require_result)
    def test_changed_emitted_artifact_or_candidate(self):
        with tempfile.TemporaryDirectory() as t:
            root=pathlib.Path(t);chain_fixture(root);p=root/'guest/src/runtime.rs';p.write_text('wrong')
            with self.assertRaises(ValueError):verify_chain(root,REV,BIN,m.require_result)
        with tempfile.TemporaryDirectory() as t:
            root=pathlib.Path(t);chain_fixture(root);p=root/'wrong_fuel.rs';p.write_text('wrong')
            with self.assertRaises(ValueError):verify_chain(root,REV,BIN,m.require_result)
    def test_expected_only_wrong_label_and_covers(self):
        for covers,expected in ((3,4),(0,1)):
            log=raw(('label',),'label',covers)
            with self.assertRaises(RuntimeError):m.require_result(1,log,('label',),'label',expected)
        with self.assertRaises(RuntimeError):m.require_result(1,raw(('other',),'other',4),('label',),'label',4)
    def test_undetermined_or_false_success(self):
        with self.assertRaises(RuntimeError):m.require_result(0,raw(('label',),None,0).replace('SUCCESS','UNDETERMINED',1),('label',),None,0)
        with self.assertRaises(RuntimeError):m.require_result(0,raw(('label',),'label',0),('label',),None,0)
    def test_incorrect_aggregate_raw_hash(self):
        with tempfile.TemporaryDirectory() as t:
            root=pathlib.Path(t);d=chain_fixture(root);d['runs']['positive_prove_leaf']['log_sha256']='0'*64;write(root/'kani_evidence.json',d)
            with self.assertRaises(ValueError):verify_chain(root,REV,BIN,m.require_result)
if __name__=='__main__':unittest.main()
