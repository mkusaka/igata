"""Synthetic orchestration checks only: no actual Rust, Cargo, Kani or network."""
import json,tempfile
from pathlib import Path
from run import artifact, capability, metadata, expected_step, record_case_raw, check_public_raw, sanitized_log, digest
def reject(fn):
    try:fn()
    except (AssertionError,ValueError,RuntimeError,KeyError):return
    raise AssertionError('negative synthetic control accepted')
def j(v):return (json.dumps(v)+'\n').encode()
help=b'  --lib\n  --harness <HARNESS_FILTER>\n  --exact\n  --target-dir <PATH>\n  --output-format <FORMAT>\n  --jobs [N]\n'
assert capability(help)==('no_direct_locked_offline_flags_graph_and_lock_identity',[])
assert capability(help+b'  --locked\n  --offline\n')==('direct_locked_offline',['--locked','--offline'])
reject(lambda:capability(help+b'  --offline\n'))
reject(lambda:capability(help.replace(b'--exact',b'--wrong')))
with tempfile.TemporaryDirectory(prefix='f35-mock-') as root:
    d=Path(root);p=d/'positive';p.mkdir();(p/'src').mkdir();(p/'src/lib.rs').write_text('synthetic')
    t=p/'ordinary-target';t.mkdir();exe=t/'exe';exe.write_bytes(b'synthetic test binary')
    row={'reason':'compiler-artifact','profile':{'test':True},'target':{'kind':['lib'],'src_path':str(p/'src/lib.rs')},'fresh':False,'package_id':p.as_uri().replace('file:','path+file:')+'#igata@0.1.0','executable':str(exe)}
    got,identity=artifact(j(row),p,t);assert got==exe and identity['test_artifact_sha256']==digest(exe.read_bytes())
    for mutate in [lambda x:x.update(fresh=True),lambda x:x.update(package_id='path+file:///wrong#igata@0.1.0'),lambda x:x.update(executable=str(p/'src/lib.rs')),lambda x:x['target'].update(src_path='/wrong'),lambda x:x['profile'].update(test=False)]:
        import copy
        x=copy.deepcopy(row);mutate(x);reject(lambda:artifact(j(x),p,t))
    reject(lambda:artifact(j(row)+j(row),p,t))
    m={'packages':[{'name':'igata','id':row['package_id'],'manifest_path':str(p/'Cargo.toml')},{'name':'wasmparser','version':'0.264.0','source':'registry+https://github.com/rust-lang/crates.io-index','id':'parser'}],'resolve':{'nodes':[{'id':row['package_id']},{'id':'parser'}]}}
    assert metadata(j(m),p)[1]['wasmparser_version']=='0.264.0'
    import copy
    for mutate in [lambda x:x['packages'][1].update(version='0.0.0'),lambda x:x['resolve']['nodes'].pop(),lambda x:x['packages'][0].update(manifest_path='/wrong')]:
        x=copy.deepcopy(m);mutate(x);reject(lambda:metadata(j(x),p))
    reject(lambda:metadata(j(m)+j(m),p))
    out=d/'out';out.mkdir();record_case_raw(out,'ordinary','positive',b'finite synthetic')
    check_public_raw(str(p/'src/lib.rs').encode(),(d,))
    check_public_raw(('file://'+str(p/'src/lib.rs')).encode(),(d,))
    check_public_raw(b'/rustc/0123456789012345678901234567890123456789/library/core/src/lib.rs')
    check_public_raw(b'https://example.invalid/public/release')
    for raw in (b'/example/private',b'file:///example/private',b'C:\\example\\private',
                str(d/'..'/'private').encode(), b'/other/path/secret',
                b'-----BEGIN PRIVATE KEY-----'):
        reject(lambda raw=raw:check_public_raw(raw,(d,)))
    assert 'private' not in sanitized_log('unexpected /example/private')
    assert sanitized_log('<runner-path-0>/src/lib.rs')=='<runner-path-0>/src/lib.rs'
    assert sanitized_log('-----BEGIN PRIVATE KEY-----')=='<redacted-secret-marker-entire-log>'
    # Use an absent destination: exclusive creation must not hide a path-gate miss.
    reject(lambda:record_case_raw(out,'ordinary','wrong_selector',b'/example/private',(d,)))
    class Mock:
        def __init__(self,code,guard):
            self.steps=[];self.scratch=d;self.out=out;self.code=code;self.guard=guard
        def observe(self):return {}
        def allowed(self,obs):return True
        def run(self,name,args,cwd,env,timeout):
            raw=self.scratch/(name+'.raw.log');raw.write_bytes(b'raw')
            rec={'name':name,'exit':self.code,'guard':self.guard,'own_child_cleanup_signals':[],'raw_log_sha256':digest(b'raw')}
            self.steps.append(rec)
            if self.code or self.guard:raise RuntimeError('expected mock')
            return rec,raw
    assert expected_step(Mock(101,None),'negative',[],{},p,101)[0]['exit']==101
    reject(lambda:expected_step(Mock(1,None),'wrong-exit',[],{},p,101))
    reject(lambda:expected_step(Mock(101,{'resource':True}),'guard',[],{},p,101))
print(json.dumps({'status':'synthetic_only_no_cargo_kani_execution','independent_wrapper_controls':23,'public_path_positive_cases':4,'redacted_log_controls':3,'parser_synthetic_source':'test_strict35.py','ordinary_model_actual':False,'kani_actual':False},sort_keys=True))
