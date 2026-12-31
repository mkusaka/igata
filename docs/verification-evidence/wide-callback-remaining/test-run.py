"""Actual previous-harness output replay and synthetic fail-closed parser controls."""
import copy,hashlib,json,tempfile,unittest
from pathlib import Path
import run

class Controls(unittest.TestCase):
    def test_actual_existing_native_harness(self):
        d=json.loads((Path(__file__).with_name('parser-actual-control.json')).read_text())
        for x in d['logs'].values():self.assertEqual(hashlib.sha256(x['text'].encode()).hexdigest(),x['sha256'])
        names=run.list_tests(d['logs']['actual-list.log']['text'])
        self.assertEqual(len(names),20)
        self.assertEqual(run.list_tests(d['logs']['actual-ignored.log']['text']),['snapshot_large_host_timing'])
        self.assertEqual(run.exact_test(d['test_name'],len(names),d['logs']['actual-one.log']['text'])['filtered'],19)
    def test_nested_stdout(self):
        s='running 1 test\ntest case::one ...    Compiling igata-guest v0.1.0\nraw nested output\nok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 41 filtered out; finished in 1.00s\n'
        self.assertEqual(run.exact_test('case::one',42,s)['passed'],1)
        for bad in [s.replace('case::one','case::another'),s.replace('41 filtered','40 filtered'),s.replace('1 passed','0 passed'),
                    s.replace('0 failed','1 failed'),s.replace('0 ignored','1 ignored'),
                    s.replace('running 1 test','running 2 tests'),s.replace('ok. 1 passed','FAILED. 1 passed'),
                    s+s,s+'extra untrusted final output\n',s.replace('test case::one ...','test case::one ... FAILED')]:
            with self.subTest(bad=bad),self.assertRaises(RuntimeError):run.exact_test('case::one',42,bad)
    def test_list_controls(self):
        self.assertEqual(run.list_tests('first: test\nsecond: test\n\n2 tests, 0 benchmarks\n'),['first','second'])
        self.assertEqual(run.list_tests('0 tests, 0 benchmarks\n'),[])
        for bad in ('first: test\nfirst: test\n2 tests, 0 benchmarks\n','first: test\n2 tests, 0 benchmarks\n','first: benchmark\n0 tests, 1 benchmark\n','wrong name: test\n1 test, 0 benchmarks\n','first: test\n'):
            with self.assertRaises(RuntimeError):run.list_tests(bad)
    def test_prior_actual_scope(self):
        run.validate_prior(Path(__file__).resolve().parent)
    def test_no_run_artifacts(self):
        with tempfile.TemporaryDirectory() as tmp:
            p=Path(tmp);src=p/'source';dev=p/'dev';src.mkdir();dev.mkdir();manifest=src/'Cargo.toml';manifest.write_text('[package]')
            artifacts=[]
            for name in run.SUITES:
                binary=dev/name;binary.write_bytes(b'synthetic')
                artifacts.append({'reason':'compiler-artifact','manifest_path':str(manifest),'target':{'name':name,'kind':['lib'] if name=='igata' else ['test']},'profile':{'test':True},'executable':str(binary)})
            binary=dev/'compiler';binary.write_bytes(b'synthetic')
            artifacts.append({'reason':'compiler-artifact','manifest_path':str(manifest),'target':{'name':'igata','kind':['bin']},'profile':{'test':False},'executable':str(binary)})
            artifacts.append({'reason':'build-finished','success':True})
            def text(rows):return '\n'.join(json.dumps(x) for x in rows)
            tests,compiler=run.build_artifacts(text(artifacts),src,dev,elf=lambda _:True)
            self.assertEqual(set(tests),set(run.SUITES));self.assertEqual(compiler,binary)
            outside=p/'out';outside.write_bytes(b'wrong')
            for field,value in [('executable',str(outside)),('manifest_path',str(outside)),('target',{'name':'igata','kind':['test']})]:
                bad=copy.deepcopy(artifacts);bad[0][field]=value
                with self.assertRaises((RuntimeError,FileNotFoundError)):run.build_artifacts(text(bad),src,dev,elf=lambda _:True)
            with self.assertRaises(RuntimeError):run.build_artifacts(text(artifacts[:-2]+artifacts[-1:]),src,dev,elf=lambda _:True)
            with self.assertRaises(RuntimeError):run.build_artifacts(text(artifacts+[artifacts[0]]),src,dev,elf=lambda _:True)
            with self.assertRaises(RuntimeError):run.build_artifacts(text(artifacts),src,dev,elf=lambda _:False)
            bad=copy.deepcopy(artifacts);bad[-1]['success']=False
            with self.assertRaises(RuntimeError):run.build_artifacts(text(bad),src,dev,elf=lambda _:True)
if __name__=='__main__':unittest.main()
