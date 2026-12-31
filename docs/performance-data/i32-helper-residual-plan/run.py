#!/usr/bin/env python3
"""One approved isolated residual helper experiment. No production or performance adoption."""
import argparse,base64,hashlib,json,os,re,shutil,traceback
from pathlib import Path
from prefix_ledger import record_prefix,validate_prefixes
from guard import Runner,sha,put,command,git,LOCK_SHA,MOLD_SHA,MOLD_VERSION,RUST,CARGO,MIN_FREE,MIN_RAM,MAX_FS_GROWTH,MAX_TARGET,MAX_ARTIFACT
NAMES=('countdown','typed-control','countdown-failure','countdown-failure-frame','downstream-chain','memory','memory-helpers','typed-scalar')
ORDINARY=('countdown','typed-control','downstream-chain','memory','memory-helpers','typed-scalar')
MATERIALS={'candidate.patch.b64','source-pins.json','stage-plan.json','README.md','actual-ghost-bridge-success-receipt.json','actual-partial-stage-receipt.json','actual-diagnosis-stage-receipt.json','guard.py','run.py','workflow.yml','success-report.py','prefix_ledger.py','synthetic-ledger.py','synthetic-ledger-receipt.json','actual-first-residual-failure-receipt.json'}
PRIOR_SHA='cb980fb3fa47e806a78c755c4d9941c36d50a4a6b636a3160fdf4a7fd8231d4f'
def read(p):return json.loads(p.read_text())

def apply_and_commit(runner,src,stage,patch,tree,parent,delta):
    assert git(src,'rev-parse','HEAD')==parent
    runner.run(stage+'-patch-check',['git','-C',src,'apply','--unidiff-zero','--index','--check',patch],timeout=30)
    runner.run(stage+'-patch-apply',['git','-C',src,'apply','--unidiff-zero','--index','--whitespace=error-all',patch],timeout=30)
    assert git(src,'write-tree')==tree;git(src,'diff','--cached','--check')
    runner.run(stage+'-local-commit',['git','-C',src,'-c','user.name=Igata experiment runner','-c','user.email=igata-experiment@example.invalid','commit','--no-gpg-sign','-m','Isolated '+stage+' experiment'],timeout=30)
    rev=git(src,'rev-parse','HEAD')
    assert git(src,'rev-parse','HEAD^{tree}')==tree and git(src,'rev-parse','HEAD^')==parent and not git(src,'status','--porcelain')
    assert set(git(src,'diff','--name-only',parent,rev).splitlines())==set(delta)
    return rev

def acquire(runner,name,url,path,digest):
    runner.run(name,['curl','--fail','--silent','--show-error','--location','--max-time','120','--proto','=https','--proto-redir','=https','--tlsv1.2',url,'-o',path],timeout=130)
    assert sha(path)==digest,name

def tools(runner,scratch,out,pins):
    testtmp=scratch/'tests-tmp';testtmp.mkdir()
    env={**os.environ,'CARGO_HOME':str(scratch/'cargo-home'),'RUSTUP_HOME':str(scratch/'compiler-rustup'),'RUSTUP_TOOLCHAIN':'1.101.0','CARGO_INCREMENTAL':'0','CARGO_PROFILE_DEV_DEBUG':'0','RUSTFLAGS':'-C link-arg=-fuse-ld=mold','CARGO_BUILD_JOBS':'1','TMPDIR':str(testtmp),'PYTHONDONTWRITEBYTECODE':'1'}
    for k in ('IGATA_RESERVATION_PROBE','IGATA_RESERVATION_SMAPS','CARGO_NET_OFFLINE','CARGO_TARGET_DIR'):env.pop(k,None)
    # Official preinstalled rustup shims live on PATH; isolated homes count against same root scratch limit.
    runner.run('install-compiler-rustup',['rustup','toolchain','install','1.101.0','--profile','minimal'],env=env,timeout=240)
    assert command(['rustc','--version'],env=env)==RUST and command(['cargo','--version'],env=env)==CARGO
    assert 'host: x86_64-unknown-linux-gnu' in command(['rustc','-Vv'],env=env)
    mold_archive=scratch/'mold.tar.gz';mold_root=scratch/'mold';mold_root.mkdir()
    acquire(runner,'fetch-mold',pins['mold_asset_url'],mold_archive,pins['mold_asset_sha256'])
    runner.run('extract-mold',['tar','-xzf',mold_archive,'-C',mold_root],timeout=35)
    mold=mold_root/'mold-3.1.0-x86_64-linux/bin/mold'
    assert sha(mold)==MOLD_SHA and command([mold,'--version'])==MOLD_VERSION
    env['PATH']=str(mold.parent)+os.pathsep+env['PATH']
    venv={**env,'RUSTUP_HOME':str(scratch/'verus-rustup'),'RUSTUP_TOOLCHAIN':'1.100.1-x86_64-unknown-linux-gnu'}
    runner.run('install-verus-rustup',['rustup','toolchain','install','1.100.1-x86_64-unknown-linux-gnu','--profile','minimal'],env=venv,timeout=240)
    archive=scratch/'verus.zip';bundle=scratch/'verus-bundle';bundle.mkdir()
    acquire(runner,'fetch-verus',pins['verus_asset_url'],archive,pins['verus_asset_sha256'])
    runner.run('extract-verus',['unzip','-q',archive,'-d',bundle],timeout=60)
    verus=bundle/'verus-x86-linux/verus';version=command([verus,'--version'],env=venv)
    assert pins['verus_version'] in version
    flags={'cargo':'build --locked --offline --release --bin igata -j1','cargo_version':CARGO.removeprefix('cargo '),'rustc':RUST.removeprefix('rustc '),'mold':'3.1.0','incremental':0,'profile_dev_debug':0,'release':'thin LTO, one codegen unit','rustflags':env['RUSTFLAGS']}
    put(out/'toolchain.json',{'rustc_verbose':command(['rustc','-Vv'],env=env),'cargo':CARGO,'mold':MOLD_VERSION,'mold_binary_sha256':MOLD_SHA,'flags':flags,'verus_version':version,'verus_archive_sha256':sha(archive),'verus_rustc':command(['rustc','-Vv'],env=venv),'runner_os':os.environ.get('RUNNER_OS'),'runner_arch':os.environ.get('RUNNER_ARCH'),'run_id':os.environ.get('GITHUB_RUN_ID'),'run_attempt':os.environ.get('GITHUB_RUN_ATTEMPT')})
    return env,venv,verus,flags

def collect_proofs(runner,proofs,out):
    """Keep actual proof inputs/receipts, logs and small generated source, not build targets."""
    if not proofs.exists():return
    dest=out/'proofs';dest.mkdir();records={}
    allowed={'.json','.log','.rs','.wat','.in','.toml','.txt','.wasm','.lock'}
    for root,dirs,files in os.walk(proofs):
        dirs[:]=[d for d in dirs if not(d=='target' or d.endswith('-target') or d in ('.git','.fingerprint','incremental','deps','build','__pycache__'))]
        for name in sorted(files):
            src=Path(root)/name
            if src.suffix not in allowed:continue
            assert src.is_file() and not src.is_symlink()
            rel=src.relative_to(proofs).as_posix();tgt=dest/rel;tgt.parent.mkdir(parents=True,exist_ok=True)
            data=src.read_bytes();raw_sha=hashlib.sha256(data).hexdigest()
            if src.suffix!='.wasm':
                data=runner.redact(data.decode('utf-8')).encode('utf-8')
            assert sum(f.stat().st_size for f in out.rglob('*') if f.is_file())+len(data)<MAX_ARTIFACT-2*1024**2
            tgt.write_bytes(data)
            records[rel]={'original_sha256':raw_sha,'artifact_sha256':sha(tgt),'bytes':len(data),'path_redacted':hashlib.sha256(data).hexdigest()!=raw_sha}
            assert runner.allowed(runner.observe())
            assert sum(f.stat().st_size for f in out.rglob('*') if f.is_file())<MAX_ARTIFACT
    put(out/'proof-raw-identities.json',records)

def compact(prefix,record):
    encoded=json.dumps(record,sort_keys=True,separators=(',',':'))
    assert len((prefix+encoded).encode())<=4096
    print(prefix+encoded,flush=True)

def counts(value,path=()):
    if isinstance(value,dict):
        if all(type(value.get(k)) is int for k in ('verified','errors','exit')):
            return [{'case':list(path),'verified':value['verified'],'errors':value['errors'],'exit':value['exit']}]
        return [x for k,v in value.items() for x in counts(v,path+(str(k),))]
    if isinstance(value,list):
        return [x for i,v in enumerate(value) for x in counts(v,path+(str(i),))]
    return []

def strict_proof(name,proofs,identity,pins):
    path=proofs/name/'evidence.json'; e=read(path)
    h=e['identifier']['compiler_sha256'] if name=='downstream-chain' else e.get('compiler_sha256',e.get('igata_binary_sha256'))
    assert h==identity['candidate_sha256']
    statuses={'typed-control':'verified_named_typed_control_artifact','countdown-failure':'verified_exact_countdown_failure_fuel_and_progress','countdown-failure-frame':'verified_exact_countdown_failure_frame','typed-scalar':'verified_named_typed_scalar_artifact'}
    if name in statuses:assert e['status']==statuses[name]
    def exact_helper(hit):
        assert hit and hit['helper_body_sha256']==pins['helper_body_sha256'] and hit['actual_generation_required'] is True
    if name=='countdown':exact_helper(e['actual_i32_add_helper'])
    if name=='typed-control':
        hits=[r for r in e['functions'] if r['export']=='RepeatUntilZero'];assert len(hits)==1
        exact_helper(hits[0]['actual_i32_add_helper'])
        assert all(r.get('actual_i32_add_helper') is None for r in e['functions'] if r['export']!='RepeatUntilZero')
    vals=counts(e)
    assert vals and any(v['exit']==0 for v in vals) and any(v['exit']==1 for v in vals)
    assert all(v['verified']>=0 and v['errors']>=0 and v['exit'] in (0,1) and (v['errors']==0)==(v['exit']==0) for v in vals)
    return {'stage':name,'proof_evidence_sha256':sha(path),'proof_result_counts':vals,'original_stage_runner_exit':0}

def strict_ordinary(name,proofs,expected):
    path=proofs/name/('chain/ordinary-evidence.json' if name=='downstream-chain' else 'ordinary-evidence.json')
    e=read(path);assert e['exit']==0
    total=next(e[k] for k in ('total_cases','result_and_fuel_cases','cases','roundtrip_and_window_cases') if type(e.get(k)) is int)
    assert total>0 and (total==expected if type(expected) is int else sum(e['cases'].values())==total)
    return {'ordinary_receipt_sha256':sha(path),'ordinary_cases':total,'original_ordinary_runner_exit':0}

def failure_observation(stage,runner,scratch,out,phase,proofs,exc,rows):
    # Only a fixed stage/phase + numeric summary, allowlisted case/diagnostic/anchor names and hashes; no raw text.
    assert stage in NAMES or stage in ('setup','completion')
    assert phase in ('setup','proof','ordinary','completion')
    prefix='d-proof-' if phase=='proof' else 'd-ordinary-'
    steps=[s for s in runner.steps if s['name']==prefix+stage]
    step=steps[-1] if steps else None
    raw=scratch/(prefix+stage+'.raw.log')
    result={'stage':stage,'phase':phase,'exit':step['exit'] if step else None,'guard':bool(step['guard']) if step else None,'status':'unverified_first_failure','candidate_adopted':False,'proof_stage_completed':False}
    if raw.is_file() and not raw.is_symlink() and raw.stat().st_size<=MAX_ARTIFACT:
        text=raw.read_text(errors='replace')
        result['raw_log_sha256']=sha(raw)
        result['solver_count_pairs']=[[int(a),int(b)] for a,b in re.findall(r'verification results:: (\d+) verified, (\d+) errors',text)][:16]
        markers={'postcondition':'postcondition not satisfied','assertion':'assertion failed','precondition':'precondition not satisfied','loop_invariant':'invariant not satisfied','rlimit':'rlimit','missing_summary':'missing verification summary'}
        result['diagnostic_anchors']={k:text.count(v) for k,v in markers.items() if v in text}
        # Raw aggregate log may contain previously passed negative cases. Do not infer causal failure.
        result['classification']='unclassified_actual_failure_with_aggregate_observations'
    else:result['classification']='first_failure_observation_incomplete'
    # Observe individually named solver logs only from the current proof output; never infer causal failure.
    allowed={'positive','wrong_counter','wrong_batch_fuel','wrong_value','wrong_fuel','wrong_remaining','wrong_progress','wrong_exit_temporary','wrong_raw_argument','chain_positive','chain_wrong_value','chain_wrong_fuel','wrong_fuel_claim','wrong_frame','wrong_store','wrong_address','wrong_window'}
    case_rows=[]
    for candidate in sorted((proofs/stage).rglob('*.log')):
        if candidate.stem not in allowed or candidate.is_symlink() or not candidate.is_file() or candidate.stat().st_size>MAX_ARTIFACT:continue
        text=candidate.read_text(errors='replace')
        vals=re.findall(r'verification results:: (\d+) verified, (\d+) errors',text)
        if len(vals)!=1:continue
        source=candidate.with_suffix('.rs')
        case_rows.append({'case':candidate.stem,'counts':[int(x) for x in vals[0]],'raw_log_sha256':sha(candidate),'source_sha256':sha(source) if source.is_file() and not source.is_symlink() else None})
        if len(case_rows)>=8:break
    result['observed_case_logs']=case_rows
    result['error_class']=type(exc).__name__ if type(exc).__name__ in ('FileExistsError','FileNotFoundError','AssertionError','RuntimeError','KeyError','StopIteration','JSONDecodeError','ValueError','TimeoutError') else 'other'
    result['proof_stage_completed']=any(r.get('stage')==stage and r.get('original_stage_runner_exit')==0 for r in rows)
    result['immutable_prefix_count']=len(list(out.glob('prefix-*.json')))
    evidence=proofs/stage/'evidence.json'
    if evidence.is_file() and not evidence.is_symlink() and evidence.stat().st_size<=MAX_ARTIFACT:
        result['partial_proof_evidence_sha256']=sha(evidence)
    put(out/'first-failure.json',result);compact('IGATA_I32_RESIDUAL_FAILURE ',result)

def main():
    p=argparse.ArgumentParser()
    for k in ('baseline-source','materials','scratch','out'):p.add_argument('--'+k,type=Path,required=True)
    a=p.parse_args();base=a.baseline_source.resolve();materials=a.materials.resolve();scratch=a.scratch.resolve();out=a.out.resolve()
    assert not scratch.exists();scratch.mkdir();out.mkdir(exist_ok=False)
    runner=Runner(scratch,out,[base,materials,scratch,out,os.environ.get('RUNNER_TEMP'),os.environ.get('GITHUB_WORKSPACE')])
    proofs=scratch/'proof-results';phase='setup';stage='setup';rows=[];failure=False
    try:
        assert runner.allowed(runner.start)
        pins=read(materials/'source-pins.json');plan=read(materials/'stage-plan.json');manifest=read(materials/'materials-sha256.json')
        assert set(manifest)==MATERIALS and all(sha(materials/n)==h for n,h in manifest.items())
        assert sha(materials/'actual-ghost-bridge-success-receipt.json')==PRIOR_SHA
        prior=read(materials/'actual-ghost-bridge-success-receipt.json')
        assert prior['status']=='actual_ghost_i32_proof_scope_complete_not_adopted' and prior['identity']['candidate_tree']==pins['candidate_tree'] and not prior['candidate_adopted'] and not prior['performance_measured']
        assert prior['actual_completion']['ordinary_cases']==1008
        assert sha(materials/'actual-partial-stage-receipt.json')=='b5db28610bf1958e2078aef8dfa4cc76fd0f7143ee28ced645544dbb6b131157'
        assert sha(materials/'actual-diagnosis-stage-receipt.json')==pins['prior_diagnosis_receipt_sha256']
        assert tuple(x['name'] for x in plan['stages'])==NAMES and tuple(x['name'] for x in plan['stages'] if x.get('ordinary'))==ORDINARY
        assert plan['exact_candidate_tree']==pins['candidate_tree']=='fbedfd356fcd6b3c8da325a58c6e0d7cc2bc6a43889e43289119d11ec2b576d0'
        assert git(base,'rev-parse','HEAD')==pins['remote_baseline'] and git(base,'rev-parse','HEAD^{tree}')==pins['baseline_tree'] and not git(base,'status','--porcelain')
        assert sha(base/'Cargo.lock')==pins['source_hashes']['Cargo.lock']==LOCK_SHA
        patch=scratch/'candidate.patch'
        patch.write_bytes(base64.b64decode((materials/'candidate.patch.b64').read_text().strip(),validate=True))
        assert sha(patch)==pins['patch_sha256']['candidate.patch']=='1b7343cccaf9b640a52bbb85973f61f9f789ba6c74a7dd310a469cbc739bddd0'
        cand=scratch/'candidate-source';runner.run('candidate-worktree',['git','-C',base,'worktree','add','--detach',cand,pins['remote_baseline']],timeout=60)
        rev=apply_and_commit(runner,cand,'candidate',patch,pins['candidate_tree'],pins['remote_baseline'],pins['normal_delta'])
        assert all(sha(cand/n)==h for n,h in {**pins['source_hashes'],**plan['source_pins']}.items())
        assert sha(cand/'verification/verify_i32.py')=='254322fd094093971255a32747d3fcc50b3006025ec44696ad22338f7323e6da'
        env,venv,verus,flags=tools(runner,scratch,out,pins)
        runner.run('cargo-fetch',['cargo','fetch','--locked','--target','x86_64-unknown-linux-gnu'],cwd=base,env=env,timeout=180)
        binary,_,_=runner.build('candidate',cand,scratch/'target-candidate',rev,pins['candidate_tree'],env,flags)
        identity={'baseline_commit':pins['remote_baseline'],'baseline_tree':pins['baseline_tree'],'candidate_commit':rev,'candidate_tree':pins['candidate_tree'],'candidate_sha256':sha(binary),'lock_sha256':LOCK_SHA,'candidate_adopted':False,'timed':False,'historical_candidate_run':prior['run_id']}
        put(out/'identity.json',identity);proofs.mkdir()
        mapping={'$V':str(cand/'verification'),'$S':str(cand/'verification/wasm_semantics.rs'),'$O':str(proofs),'$I':str(binary),'$R':str(verus)}
        def expand(argv):
            return [next((value+x[len(key):] for key,value in mapping.items() if x==key or x.startswith(key+'/')),x) for x in argv]
        for item in plan['stages']:
            stage=item['name'];phase='proof'
            runner.run('d-proof-'+stage,expand(item['argv']),env=venv,timeout=item['subprocess_timeout_seconds'])
            row=strict_proof(stage,proofs,identity,pins);rows.append(row)
            record_prefix(out,stage,phase,rows)
            if item.get('ordinary'):
                phase='ordinary';o=item['ordinary']
                runner.run('d-ordinary-'+stage,expand(o['argv']),env={**env,'CARGO_NET_OFFLINE':'true'},timeout=o['subprocess_timeout_seconds'])
                row.update(strict_ordinary(stage,proofs,o['expected_cases']));record_prefix(out,stage,phase,rows)
        stage='completion';phase='completion'
        assert not git(cand,'status','--porcelain') and sha(binary)==identity['candidate_sha256']
        assert tuple(r['stage'] for r in rows)==NAMES and tuple(r['stage'] for r in rows if 'ordinary_cases' in r)==ORDINARY
        prefix_receipts=validate_prefixes(out,rows)
        put(out/'experiment-completion.json',{'prefix_receipts':prefix_receipts,'status':'actual_residual_proof_ordinary_complete_not_adopted','proof_stages':8,'ordinary_stages':6,'rows':rows,'candidate_adopted':False,'timed':False,'identity_sha256':sha(out/'identity.json')})
    except Exception as exc:
        failure=True;failure_observation(stage,runner,scratch,out,phase,proofs,exc,rows)
        put(out/'failure.json',{'stage':stage,'phase':phase,'error_class':type(exc).__name__,'adopted':False,'completed_prefix':rows})
    try:
        collect_proofs(runner,proofs,out)
    except Exception as exc:
        failure=True;put(out/'collection-failure.json',{'error_class':type(exc).__name__})
    put(out/'resource-summary.json',{'initial':runner.start,'final':runner.observe(),'steps':runner.steps,'failure':failure,'candidate_adopted':False})
    files={f.relative_to(out).as_posix():sha(f) for f in sorted(out.rglob('*')) if f.is_file()}
    size=sum(f.stat().st_size for f in out.rglob('*') if f.is_file())
    put(out/'artifact-manifest.json',{'files':files,'bytes_before_manifest':size,'candidate_adopted':False})
    assert size+(out/'artifact-manifest.json').stat().st_size<=MAX_ARTIFACT
    assert runner.allowed(runner.observe()) and not failure,'residual first failure or final guard rejection'

if __name__=='__main__':main()
