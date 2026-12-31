"""Full parent orchestration exercised only with mock child results, not actual Cargo/Kani."""
import argparse,contextlib,io,json,sys,tempfile
from pathlib import Path
from unittest.mock import patch
import run,prepare,test_strict35
p=argparse.ArgumentParser();p.add_argument('--mock-base',type=Path,required=True);p.add_argument('--mock-control',type=Path,required=True);a=p.parse_args()
B=a.mock_base.resolve();C=a.mock_control.resolve();M=Path(__file__).resolve().parent
def dump(x):return (json.dumps(x,sort_keys=True)+'\n').encode()
class MockRunner:
    def __init__(self,scratch,out,paths):self.scratch=scratch;self.out=out;self.steps=[]
    def observe(self):return {}
    def allowed(self,obs):return True
def fake_git(src,*args):
    if args==('rev-parse','HEAD'):return run.BASE
    if args==('rev-parse','HEAD^{tree}'):return run.TREE
    if args==('status','--porcelain'):return ''
    raise AssertionError('unexpected git stage')
def scenario(root,mode):
    scratch=root/'scratch';out=root/'out'
    orig_sha=run.sha
    def mock_sha(path):
        if path==scratch/'kani-bundle.tar.gz':return run.BUNDLE_SHA
        return orig_sha(path)
    def step(runner,name,args,env,cwd,expected=0,timeout=300):
        raw=b'ok\n';case=cwd.name
        if name=='prepare-source':
            vals=((B/'src/fold.rs').read_bytes(),(B/'Cargo.toml').read_bytes(),(B/'Cargo.lock').read_bytes(),(M/'candidate.rs.in').read_bytes())
            candidates=prepare.material(*vals);cs=prepare.controls(*vals)
            dest=scratch/'cases';dest.mkdir()
            for n,b in candidates.items():
                p=dest/n;(p/'src').mkdir(parents=True)
                (p/'Cargo.toml').write_bytes(vals[1]);(p/'Cargo.lock').write_bytes(vals[2]);(p/'src/lib.rs').write_bytes(b)
            raw=dump({'harness_sha256':{n:run.digest(b) for n,b in candidates.items()},'static_rejections':cs})
        elif name=='setup-kani-local-bundle':
            p=scratch/'rustup'/'toolchains'/run.BETA/'bin';p.mkdir(parents=True);(p/'rustc').write_bytes(b'mock beta')
        elif name=='fetch-kani-bundle':(scratch/'kani-bundle.tar.gz').write_bytes(b'mock bundle')
        elif name in ('profile-before-kani','profile-after'):raw=b'minimal\n'
        elif name=='stable-rust':raw=(run.guard.RUST+'\n').encode()
        elif name=='stable-cargo':raw=(run.guard.CARGO+'\n').encode()
        elif name=='beta-version':raw=(run.BETA_VERSION+'\n').encode()
        elif name=='kani-version':raw=(run.KANI+'\n').encode()
        elif name=='beta-components':raw=('\n'.join(run.EXPECTED_COMPONENTS)+'\n').encode()
        elif name=='cargo-kani-capability':raw=b'  --lib\n  --harness <HARNESS_FILTER>\n  --exact\n  --target-dir <PATH>\n  --output-format <FORMAT>\n  --jobs [N]\n'
        elif name.endswith('-metadata-before') or name.endswith('-metadata-after'):
            pid='path+'+cwd.as_uri()+'#igata@0.1.0'
            m={'packages':[{'name':'igata','id':pid,'manifest_path':str(cwd/'Cargo.toml')},{'name':'wasmparser','version':'0.264.0','source':'registry+https://github.com/rust-lang/crates.io-index','id':'parser'}],'resolve':{'nodes':[{'id':pid},{'id':'parser'}]}}
            if mode=='metadata-drift' and name=='positive-metadata-after':m['resolve']['extra']='unexpected'
            raw=dump(m)
        elif name.endswith('-ordinary-build'):
            t=cwd/'ordinary-target';t.mkdir();exe=t/'exe';exe.write_bytes(case.encode())
            pid='path+'+cwd.as_uri()+'#igata@0.1.0'
            if mode=='foreign-package' and case=='positive':pid='path+file:///foreign#igata@0.1.0'
            raw=dump({'reason':'compiler-artifact','profile':{'test':True},'target':{'kind':['lib'],'src_path':str(cwd/'src/lib.rs')},'fresh':False,'package_id':pid,'executable':str(exe)})
        elif name.endswith('-ordinary'):
            _,_,code,raw,_=test_strict35.example('ordinary',case);assert code==expected
        elif name.endswith('-kani'):
            (cwd/'kani-target').mkdir()
            _,_,code,raw,_=test_strict35.example('kani',case);assert code==expected
            if mode in ('withheld-path','withheld-missing-cover') and case=='positive':raw=b'Private compiler location: /example/private/source.rs\n'+raw
            if mode in ('missing-cover','withheld-missing-cover') and case=='positive':raw=raw.replace(b'iget index 1',b'unrelated')
        else:
            assert name in ('setup-minimal','install-stable','kani-install','prefetch-locked','prefetch-offline-confirm'),name
        (runner.scratch/(name+'.raw.log')).write_bytes(raw)
        rec={'name':name,'exit':expected,'guard':None,'raw_log_sha256':run.digest(raw)};runner.steps.append(rec)
        return rec,raw
    argv=['run.py','--base',str(B),'--control',str(C),'--materials',str(M),'--scratch',str(scratch),'--out',str(out)]
    error=False
    with patch.object(sys,'argv',argv),patch.object(run,'OomRunner',MockRunner),patch.object(run,'git',fake_git),patch.object(run,'sha',mock_sha),patch.object(run,'expected_step',step),contextlib.redirect_stdout(io.StringIO()) as captured:
        try:run.main()
        except (AssertionError,ValueError,RuntimeError):error=True
    state=json.loads((out/'completion.json').read_text())
    if mode in ('complete','withheld-path'):
        assert not error and state['status']=='actual_structured_bounded_selector_attestation_complete_not_adopted'
        assert json.loads((out/'strict-aggregate.json').read_text())['verified_case_count']==8
        assert captured.getvalue().count('IGATA_F35_CASE ')==8 and 'IGATA_F35_COMPLETE ' in captured.getvalue()
        if mode=='withheld-path':assert state['case_results']['kani/positive']['original_public_path_gate']=='withheld_by_unchanged_path_gate'
        assert not list(out.glob('*-exact-raw.log')) and '/example/private' not in captured.getvalue() and not any(b'/example/private' in f.read_bytes() for f in out.iterdir() if f.is_file())
    else:
        assert error and state['status']=='unaccepted_partial' and 'IGATA_F35_COMPLETE ' not in captured.getvalue()
    return {'mock_case':mode,'expected_failure':error,'case_count':len(state['case_results']),'no_real_child':True}
results=[]
for mode in ('complete','withheld-path','metadata-drift','foreign-package','missing-cover','withheld-missing-cover'):
    with tempfile.TemporaryDirectory(prefix='f35-orchestration-') as d:results.append(scenario(Path(d),mode))
print(json.dumps({'status':'synthetic_full_parent_orchestration_only','actual_compiler_runtime_or_kani':False,'scenarios':results},sort_keys=True))
