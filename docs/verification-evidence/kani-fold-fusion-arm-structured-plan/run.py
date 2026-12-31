"""One bounded, isolated source-only selector model experiment. No Igata compiler build."""
import argparse, hashlib, json, os, re, shutil, sys, time, urllib.parse
from pathlib import Path
import guard
from identity_observe import parse as parse_identity, EXPECTED_COMPONENTS
from footprint import oom_counters, BETA
import strict35
import structured35

BASE='3b629a51d28477dbfa3c4271938eed2bd402962073dbb15bdff1e180e750c6ff'
TREE='ee53daaaab2d646d2a2c15270105c934fee05b2f6e16c748793f7ed492b5b9ef'
BUNDLE='https://github.com/model-checking/kani/releases/download/kani-0.69.0/kani-0.69.0-x86_64-unknown-linux-gnu.tar.gz'
# The release checksum is only the exact 64-hex approved prior receipt.
BUNDLE_SHA='1e1085ea784c153027bc0160b37fc530efbebad31751158f2a8063684de23e35'
QUALIFY_SHA='4e12c91977b2dea3fcaacb236e1a13e9204c12b115036c4f7d76f08053432d27'
PRIOR_SHA='7c890dcefe7b710eeceed98ab3b050a9fc15f0051bd09db98608ef5c4b7b55b8'
KANI='Kani Rust Verifier 0.69.0 (standalone)\nCBMC 6.11.0'
BETA_VERSION='rustc 1.102.0-beta.1 (0330530c0 2026-12-21)'
CAP=8*1024**2
guard.MAX_ARTIFACT=CAP
sha=guard.sha
put=guard.put
git=guard.git
CASES=tuple(strict35.MATERIAL)

class OomRunner(guard.Runner):
    def __init__(self,*args):
        self.baseline_oom=oom_counters()
        super().__init__(*args)
        self.deadline=time.monotonic()+42*60
    def redact(self,value):
        return sanitized_log(super().redact(value))
    def observe(self):
        obs=super().observe();obs.update(oom_counters());return obs
    def allowed(self,obs):
        return super().allowed(obs) and all(obs[k]==v for k,v in self.baseline_oom.items())

def bounded_out(out):
    assert all(not p.is_symlink() for p in out.rglob('*'))
    assert sum(p.stat().st_size for p in out.rglob('*') if p.is_file())<=CAP

def expected_step(runner,name,args,env,cwd,expected=0,timeout=300):
    n=len(runner.steps)
    try:
        receipt,raw=runner.run(name,args,cwd=cwd,env=env,timeout=timeout)
    except RuntimeError:
        if expected==0 or len(runner.steps)!=n+1:raise
        receipt=runner.steps[-1];raw=runner.scratch/(name+'.raw.log')
        if receipt['name']!=name or receipt['exit']!=expected or receipt['guard'] is not None:raise
    assert len(runner.steps)==n+1 and receipt['exit']==expected and receipt['guard'] is None
    assert not receipt['own_child_cleanup_signals'] and runner.allowed(runner.observe())
    assert sha(raw)==receipt['raw_log_sha256']
    bounded_out(runner.out)
    return receipt,raw.read_bytes()

def digest(b):return hashlib.sha256(b).hexdigest()
# Exact raw evidence may name only this job's known roots or the compiler's
# standard library source-location namespace. Unknown absolute paths fail
# closed before publishing the original case log; no user path is enumerated.
ABS_PATH=re.compile(r'(?<![A-Za-z0-9_.+@%~/-])/(?:[A-Za-z0-9._+@%~-]+/)*[A-Za-z0-9._+@%~-]+')
FILE_URI=re.compile(r'file://[^\s"\'<>]+')
WINDOWS_ABS=re.compile(r'(?<![A-Za-z0-9_])(?:[A-Za-z]:\\|\\\\)[^\s"\'<>]+')
SECRET_MARKER=re.compile(r'-----BEGIN (?:[A-Z]+ )?PRIVATE KEY-----')
def public_path_tokens(text):
    yield from ABS_PATH.finditer(text)
    yield from FILE_URI.finditer(text)
    yield from WINDOWS_ABS.finditer(text)
def path_allowed(token,roots):
    if token.startswith('file://'):
        url=urllib.parse.urlparse(token)
        if url.scheme!='file' or url.netloc:return False
        token=url.path
    decoded=urllib.parse.unquote(token)
    p=Path(decoded)
    if not p.is_absolute() or '..' in p.parts:return False
    if re.fullmatch(r'/rustc/[0-9a-f]{40}/library(?:/[A-Za-z0-9._+-]+)+',decoded):return True
    resolved=p.resolve()
    return any(root!=Path('/') and root.is_absolute() and resolved.is_relative_to(root) for root in roots)
def check_public_raw(raw,allowed_roots=()):
    text=strict35.ANSI.sub('',raw.decode('utf-8','strict'))
    roots=tuple(Path(p).resolve() for p in allowed_roots)
    assert not SECRET_MARKER.search(text)
    assert all(path_allowed(m.group(),roots) for m in public_path_tokens(text))
def raw_publication_observation(raw,allowed_roots=()):
    text=strict35.ANSI.sub('',raw.decode('utf-8','strict'))
    assert not SECRET_MARKER.search(text)
    try:
        check_public_raw(raw,allowed_roots)
    except AssertionError:
        roots=tuple(Path(p).resolve() for p in allowed_roots)
        # Confirm the precise predeclared path-only reason, not any arbitrary assertion.
        assert any(not path_allowed(m.group(),roots) for m in public_path_tokens(text))
        return 'withheld_by_unchanged_path_gate'
    return 'allowed_but_raw_not_published'
def sanitized_log(text):
    if SECRET_MARKER.search(text):return '<redacted-secret-marker-entire-log>'
    # This runs after the known job-root substitutions. Relative suffixes
    # following those fixed placeholders are not absolute paths.
    protected=re.compile(r'<runner-path-\d+>(?:/[A-Za-z0-9._+@%~-]+)*')
    valid_spans=[m.span() for m in protected.finditer(text)]
    bad=[m.span() for m in public_path_tokens(text)
         if not any(lo<=m.start() and m.end()<=hi for lo,hi in valid_spans)
         and not path_allowed(m.group(),())]
    for lo,hi in sorted(set(bad),reverse=True):text=text[:lo]+'<redacted-unexpected-absolute-path>'+text[hi:]
    return text
def record_case_raw(out,mode,case,raw,allowed_roots=()):
    assert mode in ('kani','ordinary') and case in CASES
    check_public_raw(raw,allowed_roots)
    path=out/(mode+'-'+case+'-exact-raw.log')
    assert sum(p.stat().st_size for p in out.rglob('*') if p.is_file())+len(raw)<=CAP
    with path.open('xb') as f:f.write(raw)
    assert sha(path)==digest(raw)

def compact(prefix,obj):
    s=prefix+json.dumps(obj,sort_keys=True,separators=(',',':'));assert len(s.encode())<=4096;print(s,flush=True)

def material_state(pkg,case):
    state={'source_sha256':sha(pkg/'src/lib.rs'),'manifest_sha256':sha(pkg/'Cargo.toml'),'lock_sha256':sha(pkg/'Cargo.lock')}
    assert state=={'source_sha256':strict35.MATERIAL[case],'manifest_sha256':strict35.MANIFEST,'lock_sha256':strict35.LOCK}
    return state

def package_path(idval):
    assert isinstance(idval,str) and idval.startswith('path+file://')
    url=idval.removeprefix('path+').split('#',1)[0];p=urllib.parse.urlparse(url)
    assert p.scheme=='file' and not p.netloc
    return Path(urllib.parse.unquote(p.path)).resolve()

def artifact(raw,pkg,target):
    messages=[]
    for line in raw.splitlines():
        if line.startswith(b'{'):messages.append(json.loads(line))
    rows=[x for x in messages if x.get('reason')=='compiler-artifact' and x.get('profile',{}).get('test') is True and 'lib' in x.get('target',{}).get('kind',[])]
    assert len(rows)==1
    row=rows[0];declared_exe=Path(row['executable']);assert not declared_exe.is_symlink();exe=declared_exe.resolve()
    assert row['fresh'] is False and package_path(row['package_id'])==pkg.resolve() and Path(row['target']['src_path']).resolve()==(pkg/'src/lib.rs').resolve()
    assert exe.is_relative_to(target.resolve()) and exe.is_file() and not exe.is_symlink() and exe.stat().st_size>0
    return exe,{'package_id_is_candidate':True,'test_artifact_fresh':False,'test_artifact_sha256':sha(exe)}

def metadata(raw,pkg):
    # cargo emits one JSON line to stdout; stderr may contain progress lines.
    lines=[x for x in raw.splitlines() if x.startswith(b'{')]
    assert len(lines)==1
    d=json.loads(lines[0]);packages=d['packages']
    roots=[p for p in packages if p['name']=='igata' and Path(p['manifest_path']).resolve()==(pkg/'Cargo.toml').resolve()]
    ws=[p for p in packages if p['name']=='wasmparser' and p['version']=='0.264.0' and p['source']=='registry+https://github.com/rust-lang/crates.io-index']
    assert len(roots)==len(ws)==1 and package_path(roots[0]['id'])==pkg.resolve()
    ids={x['id'] for x in d['resolve']['nodes']};assert roots[0]['id'] in ids and ws[0]['id'] in ids
    return digest(lines[0]),{'package_id_is_candidate':True,'wasmparser_version':'0.264.0','resolved_graph_sha256':digest(json.dumps(d['resolve'],sort_keys=True,separators=(',',':')).encode()),'package_count':len(packages)}

def capability(raw):
    t=raw.decode('utf-8','strict')
    flag=lambda n:bool(re.search(r'(?m)^\s*(?:-\w,\s*)?--'+re.escape(n)+r'(?=\s|[=<]|$)',t))
    assert all(flag(n) for n in ('lib','harness','exact','target-dir','output-format','jobs'))
    direct=flag('locked'),flag('offline')
    assert direct in ((True,True),(False,False))
    return ('direct_locked_offline' if direct[0] else 'no_direct_locked_offline_flags_graph_and_lock_identity'),(['--locked','--offline'] if direct[0] else [])

def remove_target(target,scratch):
    assert target.is_dir() and not target.is_symlink() and target.resolve().is_relative_to(scratch.resolve()) and target.name in ('ordinary-target','kani-target')
    shutil.rmtree(target)

def main():
    p=argparse.ArgumentParser()
    for k in ('base','control','materials','scratch','out'):p.add_argument('--'+k,type=Path,required=True)
    a=p.parse_args();base=a.base.resolve();control=a.control.resolve();m=a.materials.resolve();scratch=a.scratch.resolve();out=a.out.resolve()
    scratch.mkdir(exist_ok=False);out.mkdir(exist_ok=False)
    env={**os.environ,'CARGO_HOME':str(scratch/'cargo-home'),'RUSTUP_HOME':str(scratch/'rustup'),'RUSTUP_TOOLCHAIN':'1.101.0','CARGO_INCREMENTAL':'0','CARGO_PROFILE_DEV_DEBUG':'0','CARGO_BUILD_JOBS':'1','TMPDIR':str(scratch/'tmp'),'PYTHONDONTWRITEBYTECODE':'1','CARGO_TERM_COLOR':'never'}
    (scratch/'tmp').mkdir();runner=OomRunner(scratch,out,[scratch,out,base,control,m]);rows=[];state={'status':'unaccepted','case_results':{},'candidate_adopted':False};stage='identity'
    try:
        assert sha(control/'docs/verification-evidence/kani-standalone-minimal-setup-actual-success.json')==QUALIFY_SHA
        assert sha(control/'docs/verification-evidence/i32-helper-kani-minimal-replay-actual-success.json')==PRIOR_SHA
        assert git(base,'rev-parse','HEAD')==BASE and git(base,'rev-parse','HEAD^{tree}')==TREE and not git(base,'status','--porcelain')
        only=json.loads((m/'source_only.json').read_text());assert only['candidate_sha256']==strict35.MATERIAL and only['ordinary_cases_executed']==only['symbolic_cases_executed']==0
        stage='prepare-source'
        _,raw=expected_step(runner,stage,[sys.executable,'-B',m/'prepare.py','--repo',base,'--prepare-dir',scratch/'cases'],env,base)
        prep=json.loads(raw);assert prep['harness_sha256']==strict35.MATERIAL and prep['static_rejections']==only['static_rejections']
        for case in CASES:material_state(scratch/'cases'/case,case)
        stage='setup-minimal'
        expected_step(runner,stage,['rustup','set','profile','minimal'],env,base)
        expected_step(runner,'install-stable',['rustup','toolchain','install','1.101.0','--profile','minimal'],env,base,timeout=300)
        def ident(label,kind,args,expected):
            _,r=expected_step(runner,label,args,env,base)
            value=parse_identity(kind,r.decode());assert value==expected
            return value
        ident('profile-before-kani','profile',['rustup','show','profile'],'minimal')
        ident('stable-rust','rust-version',['rustc','--version'],guard.RUST)
        ident('stable-cargo','rust-version',['cargo','--version'],guard.CARGO)
        stage='kani-install';cli=scratch/'kani-cli';env['KANI_HOME']=str(scratch/'kani-home')
        expected_step(runner,stage,['cargo','install','--locked','--version','0.69.0','--root',cli,'kani-verifier'],env,base,timeout=900)
        env['PATH']=str(cli/'bin')+os.pathsep+env['PATH'];bundle=scratch/'kani-bundle.tar.gz'
        expected_step(runner,'fetch-kani-bundle',['curl','--fail','--show-error','--silent','--location','--max-time','120','--proto','=https','--proto-redir','=https','--tlsv1.2',BUNDLE,'-o',bundle],env,base,timeout=150);assert sha(bundle)==BUNDLE_SHA
        expected_step(runner,'setup-kani-local-bundle',['cargo','kani','setup','--use-local-bundle',bundle],env,base,timeout=480)
        bp=scratch/'rustup'/'toolchains'/BETA;assert (bp/'bin/rustc').is_file()
        ident('beta-version','rust-version',[bp/'bin/rustc','--version'],BETA_VERSION)
        ident('kani-version','kani-version',['kani','--version'],KANI)
        ident('beta-components','components',['rustup','component','list','--installed','--toolchain',BETA],{'known':EXPECTED_COMPONENTS,'unknown_count':0})
        ident('profile-after','profile',['rustup','show','profile'],'minimal')
        stage='prefetch-locked'
        expected_step(runner,stage,['cargo','fetch','--locked'],env,scratch/'cases'/'positive',timeout=300)
        env['CARGO_NET_OFFLINE']='true'
        expected_step(runner,'prefetch-offline-confirm',['cargo','fetch','--locked','--offline'],env,scratch/'cases'/'positive')
        stage='cargo-kani-capability';_,help_raw=expected_step(runner,stage,['cargo','kani','--help'],env,base)
        mode,locked_flags=capability(help_raw);state['lock_mode']=mode
        compact('IGATA_F35_SETUP ',{'actual_beta':BETA_VERSION,'kani':KANI,'profile':'minimal','lock_mode':mode,'lock_sha256':strict35.LOCK,'help_sha256':digest(help_raw),'candidate_adopted':False})
        for case in CASES:
            pkg=scratch/'cases'/case;before=material_state(pkg,case)
            stage=case+'-metadata-before';_,meta_before=expected_step(runner,stage,['cargo','metadata','--locked','--offline','--format-version','1'],env,pkg)
            md_before,graph=metadata(meta_before,pkg)
            ot=pkg/'ordinary-target';kt=pkg/'kani-target';assert not ot.exists() and not kt.exists()
            oenv={**env,'CARGO_TARGET_DIR':str(ot)}
            stage=case+'-ordinary-build';_,build=expected_step(runner,stage,['cargo','test','--locked','--offline','--lib','--no-run','--message-format=json'],oenv,pkg,timeout=480)
            exe,identity=artifact(build,pkg,ot);stage=case+'-ordinary'
            expectation=0 if case=='positive' else 101
            proc,raw=expected_step(runner,stage,[exe,'--exact','ordinary::four_row_wiring','--test-threads=1'],oenv,pkg,expected=expectation)
            assert sha(exe)==identity['test_artifact_sha256']
            after=material_state(pkg,case);binding={**{k.replace('_sha256','_before_sha256'):v for k,v in before.items()},**{k.replace('_sha256','_after_sha256'):v for k,v in after.items()},'cwd_is_candidate':True,**identity}
            state['case_results']['ordinary/'+case]=structured35.seal_case('ordinary',case,proc['exit'],raw,binding,raw_publication_observation,(scratch,base,control,m));rows.append(('ordinary',case,proc['exit'],raw,binding));compact('IGATA_F35_CASE ',{'mode':'ordinary','case':case,**state['case_results']['ordinary/'+case]})
            remove_target(ot,scratch);assert runner.allowed(runner.observe())
            kenv={**env,'CARGO_TARGET_DIR':str(kt)}
            stage=case+'-kani';expectation=0 if case=='positive' else 1
            proc,raw=expected_step(runner,stage,['cargo','kani','--lib','--harness','four_row_fold_selector','--exact','--output-format','regular','--jobs','1','--target-dir',kt,*locked_flags],kenv,pkg,expected=expectation,timeout=420)
            text=strict35.ANSI.sub('',raw.decode('utf-8','strict'))
            harnesses=re.findall(r'(?m)^\s*Checking harness\s+([A-Za-z0-9_:]+)(?:\.\.\.)?\s*$',text)
            assert harnesses in (['four_row_fold_selector'],['igata::four_row_fold_selector'])
            assert kt.is_dir() and kt.resolve().is_relative_to(pkg.resolve()) and material_state(pkg,case)==before
            # Same original lock and graph after the exact case.
            stage=case+'-metadata-after';_,meta_after=expected_step(runner,stage,['cargo','metadata','--locked','--offline','--format-version','1'],env,pkg)
            md_after,g2=metadata(meta_after,pkg);assert md_after==md_before and g2==graph
            after=material_state(pkg,case);binding={**{k.replace('_sha256','_before_sha256'):v for k,v in before.items()},**{k.replace('_sha256','_after_sha256'):v for k,v in after.items()},'cwd_is_candidate':True,'harness_is_candidate':True,'target_is_case_bound':True}
            state['case_results']['kani/'+case]=structured35.seal_case('kani',case,proc['exit'],raw,binding,raw_publication_observation,(scratch,base,control,m));rows.append(('kani',case,proc['exit'],raw,binding));compact('IGATA_F35_CASE ',{'mode':'kani','case':case,**state['case_results']['kani/'+case]})
            put(out/(case+'-binding.json'),{'case':case,'ordinary':identity,'kani':binding,'metadata_before_sha256':md_before,'metadata_after_sha256':md_after,**graph,'mode':mode})
            remove_target(kt,scratch);assert runner.allowed(runner.observe())
        stage='aggregate';assert git(base,'rev-parse','HEAD')==BASE and not git(base,'status','--porcelain')
        accepted=structured35.seal_aggregate(rows,state['case_results'],raw_publication_observation,(scratch,base,control,m));put(out/'strict-aggregate.json',accepted);state.update(status='actual_structured_bounded_selector_attestation_complete_not_adopted',aggregate_sha256=sha(out/'strict-aggregate.json'))
    except Exception as exc:
        state.update(stage=stage,failure_class=type(exc).__name__,status='unaccepted_partial')
        if runner.steps:
            q=runner.steps[-1];state['last_process']={k:q[k] for k in ('name','exit','guard','raw_log_sha256')}
        # Only fixed stage/category values in public compact failure. Exact raw logs
        # are retained subject to the original evidence limit, not free text.
        last=runner.steps[-1] if runner.steps else None
        compact('IGATA_F35_FAILURE ',{'stage':stage,'failure_class':type(exc).__name__ if type(exc).__name__ in ('AssertionError','ValueError','RuntimeError','FileNotFoundError','KeyError','JSONDecodeError') else 'other','completed':list(state['case_results']),'last_process':{'name':last['name'],'exit':last['exit'],'guard':bool(last['guard']),'raw_log_sha256':last['raw_log_sha256']} if last else None})
        raise RuntimeError('bounded structured selector experiment incomplete') from None
    finally:
        # Original bytes are private ephemeral runner inputs. No exact or
        # redacted catch-all case log is included in the publication directory.
        preservation={}
        for case in CASES:
            for mode_name in ('ordinary','kani'):
                src=scratch/(case+'-'+mode_name+'.raw.log')
                key=mode_name+'/'+case
                if src.is_file():
                    preservation[key]={'sha256':sha(src),'bytes':src.stat().st_size,'raw_publication':'not_published_structured_scope'}
                if key in state['case_results']:
                    accepted=state['case_results'][key]
                    assert key in preservation
                    assert preservation[key]['sha256']==accepted['raw_sha256'] and preservation[key]['bytes']==accepted['raw_bytes']
        state['raw_case_preservation']=preservation
        if state['status']=='actual_structured_bounded_selector_attestation_complete_not_adopted':
            assert len(preservation)==8 and all('sha256' in r for r in preservation.values())
        assert not list(out.glob('*-exact-raw.log'))
        put(out/'completion.json',state)
        bounded_out(out)
    compact('IGATA_F35_COMPLETE ',{'status':state['status'],'aggregate_sha256':state['aggregate_sha256'],'completion_sha256':sha(out/'completion.json'),'candidate_adopted':False})
if __name__=='__main__':
    try:main()
    except Exception:
        print('IGATA_F35_TERMINAL no complete structured attestation',flush=True)
        sys.exit(1)
