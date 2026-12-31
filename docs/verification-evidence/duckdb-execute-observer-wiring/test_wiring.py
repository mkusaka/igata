"""Synthetic parity, actual historical Python code; subprocess Popen strictly mocked."""
import contextlib,errno,importlib.util,io,json,pathlib,struct,subprocess,sys,tempfile,unittest
from unittest.mock import patch
from observe import CASES
from observed_execute import run_observed,final_observation,sha,PROFILES,load_source,put
SOURCE=pathlib.Path(sys.argv.pop(1)).resolve(strict=True)
DRIVER=pathlib.Path(sys.argv.pop(1)).resolve(strict=True) if len(sys.argv)>1 else SOURCE.with_name('duckdb-constructors-opt-s.py')
assert sha(DRIVER)=='bcc1c4dd4e338d6a72e44ab0772602853ade59908a1f70fbd74c4d1db9fbc9b2'
spec=importlib.util.spec_from_file_location('exact_original_driver',DRIVER); original_driver=importlib.util.module_from_spec(spec);spec.loader.exec_module(original_driver)


def raw(profile):
    names=sorted(CASES[profile]);return (f'running {len(names)} tests\n'+''.join(f'test {n} ... ok\n' for n in names)+f'test result: ok. {len(names)} passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n').encode()


class Proc:
    def __init__(self,k):self.returncode=k
    def poll(self):return self.returncode
    def wait(self,**kw):return self.returncode


def mocked(code,log,error=None):
    def spawn(cmd,*a,**k):
        if error:raise error
        k['stdout'].write(log);k['stdout'].flush();return Proc(code)
    return spawn


def fixtures(work,profile):
    work.mkdir();(work/'target').mkdir();(work/'guest').mkdir();(work/'diagnostics').mkdir();b=work/'target'/'test-exact'
    fake=bytearray(64);fake[:7]=b'\x7fELF\x02\x01\x01';struct.pack_into('<HHI',fake,16,3,62,1);b.write_bytes(fake);digest=sha(b)
    put(work/'diagnostics/build.json',{'exit':0,'test_executable':'target/test-exact','test_binary_sha256':digest})
    _,_,_,n=PROFILES[profile];names={'igata-guest','igata-support'}|{f'igata-group{i}' for i in range(n-2)}
    # Profile input shape mirrors exact real prior gate; no actual compiler artifact.
    profile_path=work/'profile.json';profile_path.write_text(json.dumps(dict(profile={'opt_level':'s'},libraries={n:{} for n in names},test_binary_sha256=digest,test_binary_bytes=64,test_artifacts=1,build_finished=True)))
    return b,profile_path


class WiringParity(unittest.TestCase):
    def compare(self,profile,code,log,error=None,mutate=None,guard=None):
        with tempfile.TemporaryDirectory(prefix='duckdb-observer-synthetic-') as tmp:
            root=pathlib.Path(tmp);observed=root/'observed';before=root/'original';b,pr=fixtures(observed,profile);oldb,_=fixtures(before,profile)
            if mutate:mutate(b,pr);mutate(oldb,before/'profile.json')
            m=load_source(SOURCE);name,case,count,_=PROFILES[profile];args=__import__('argparse').Namespace(test_name=name,required_case=case,min_passed=count,stage='execute')
            with contextlib.redirect_stdout(io.StringIO()),patch.object(subprocess,'Popen',side_effect=mocked(code,log,error)) as mocked_old:
                try:old=m.execute(args,before,before/'diagnostics')
                except (OSError,RuntimeError,ValueError,KeyError):old=1
            with contextlib.redirect_stdout(io.StringIO()),patch.object(subprocess,'Popen',side_effect=mocked(code,log,error)) as mocked_new:
                current=run_observed(SOURCE,observed,pr,profile,observed/'events')
            old_log=before/'diagnostics/test.log';new_log=observed/'diagnostics/test.log'
            if new_log.exists() and old_log.exists():self.assertEqual(old_log.read_bytes(),new_log.read_bytes())
            # Directly execute the pinned original exact outer oracle parser.
            # No reimplemented permissive count check.
            def exact_parse(status,path):
                if status!=0:return False
                try:original_driver.exact_test(path,case,count);return True
                except (OSError,RuntimeError,ValueError):return False
            exact=exact_parse(current,new_log)
            if exact and not mutate:self.assertTrue(exact_parse(old,old_log))
            result=final_observation(profile,observed/'events',new_log,{'exit':current,'reason':guard},exact)
            if old!=current:self.assertIsNotNone(mutate) # stricter prelaunch provenance may reject
            return result,old,current,mocked_old.call_count,mocked_new.call_count

    def test_exact_known_profiles_compare(self):
        for p in PROFILES:
            x,old,new,a,b=self.compare(p,0,raw(p));self.assertTrue(x['accepted']);self.assertEqual((old,new,a,b),(0,0,1,1))
    def test_child_nonzero_preserved(self):
        x,old,new,a,b=self.compare('tiny',7,b'panic\n');self.assertEqual(x['classification'],'child_nonzero_exit');self.assertEqual(x['facts']['child_exit'],7);self.assertEqual((old,new,a,b),(1,1,1,1))
    def test_child_signal_preserved(self):
        x,old,new,a,b=self.compare('tiny',-11,b'');self.assertEqual(x['classification'],'child_signal');self.assertEqual(x['facts']['child_signal'],11);self.assertEqual((old,new,a,b),(1,1,1,1))
    def test_child_zero_missing_case(self):
        x,old,new,a,b=self.compare('tiny',0,b'running 8 tests\n');self.assertEqual(x['classification'],'child_zero_oracle_unaccepted');self.assertEqual(x['facts']['child_exit'],0);self.assertEqual((old,new),(1,1))
    def test_duplicate_wrong_case_never_passes(self):
        for r in (raw('tiny')+raw('tiny'),raw('tiny').replace(b'0 filtered',b'1 filtered'),raw('official'),raw('tiny').replace(b'duckdb_init_host::tests::registers_only_known_bounded_metadata',b'unknown_test'),raw('tiny')+b'x'*(1024*1024)):
            x,*_=self.compare('tiny',0,r);self.assertFalse(x['accepted'])
    def test_missing_or_changed_binary_prelaunch(self):
        def changed(b,p):b.write_bytes(b'changed')
        def missing(b,p):b.unlink()
        for f in (changed,missing):
            x,old,new,a,b=self.compare('tiny',0,raw('tiny'),mutate=f);self.assertEqual((old,new,a,b),(1,1,0,0));self.assertEqual(x['classification'],'prelaunch_binary_identity_unverified')
        def changed_format(b,p):
            b.write_bytes(b'not an ELF');pr=json.loads(p.read_text());pr.update(test_binary_sha256=sha(b),test_binary_bytes=b.stat().st_size);p.write_text(json.dumps(pr));br=b.parent.parent/'diagnostics/build.json';v=json.loads(br.read_text());v['test_binary_sha256']=sha(b);br.write_text(json.dumps(v))
        x,old,new,a,b=self.compare('tiny',0,raw('tiny'),mutate=changed_format);self.assertEqual((old,new,a,b),(0,1,1,0));self.assertEqual(x['facts']['binary_identity'],'wrong_format')
    def test_spawn_error_no_return(self):
        x,old,new,a,b=self.compare('tiny',0,b'',error=FileNotFoundError(errno.ENOENT,'withheld'))
        self.assertEqual(x['classification'],'spawn_error');self.assertEqual(x['facts']['launch_error'],'missing_file');self.assertIsNone(x['facts']['child_exit']);self.assertEqual((old,new,a,b),(1,1,1,1))
    def test_guard_or_partial_or_tampered_unaccepted(self):
        x,*_=self.compare('tiny',0,raw('tiny'),guard='stage timeout');self.assertEqual(x['classification'],'outer_resource_or_observation_rejection')
        with tempfile.TemporaryDirectory(prefix='duckdb-observer-synthetic-') as tmp:
            d=pathlib.Path(tmp);events=d/'events';events.mkdir();put(events/'attempted.json',{'attempted':True});x=final_observation('tiny',events,d/'test.log',None,False);self.assertFalse(x['accepted'])
            put(events/'returned.json',{'returncode':0});x=final_observation('tiny',events,d/'test.log',None,False);self.assertEqual(x['classification'],'observation_record_rejected')
            put(events/'other.json',{'secret':'private marker'});x=final_observation('tiny',events,d/'test.log',None,False);self.assertNotIn('private marker',json.dumps(x));self.assertFalse(x['accepted'])

if __name__=='__main__':unittest.main()
