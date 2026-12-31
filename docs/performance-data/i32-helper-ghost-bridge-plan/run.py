#!/usr/bin/env python3
"""One approved narrow ghost-only i32 proof retry. No prior experiment repeats or performance claims."""
import argparse,base64,hashlib,json,os,re,shutil,traceback,sys
from pathlib import Path
from importlib.util import spec_from_file_location,module_from_spec
from guard import Runner,sha,put,command,git,LOCK_SHA,MOLD_SHA,MOLD_VERSION,RUST,CARGO,MIN_FREE,MIN_RAM,MAX_FS_GROWTH,MAX_TARGET,MAX_ARTIFACT
OPS=('add','mul','and','rotl')
MATERIALS={'candidate.patch.b64','source-pins.json','guard.py','actual-partial-stage-receipt.json','failure-receipt.py','test-failure-receipt.py','failure-observer-synthetic-receipt.json','run.py','success-report.py','workflow.yml','synthetic.py','synthetic-receipt.json','README.md','leaf-bridge.patch','ghost-source-prep-receipt.json','actual-diagnosis-stage-receipt.json','independent-c-bridge-evidence.json','overlay-erasure.py','test-overlay-erasure.py','overlay-erasure-synthetic-receipt.json'}
PRIOR_SHA='b5db28610bf1958e2078aef8dfa4cc76fd0f7143ee28ced645544dbb6b131157'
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
def check_proof(path,identity,pins):
    e=read(path/'evidence.json')
    assert e['igata_binary_sha256']==identity['candidate_sha256'] and set(e['operators'])==set(OPS)
    result={}
    for op in OPS:
        x=e['operators'][op];helper=x.get('actual_i32_add_helper')
        if op=='add':
            assert helper and helper['helper_body_sha256']==pins['helper_body_sha256']
            assert helper['actual_generation_required'] is True
            assert re.fullmatch('[a-f0-9]{64}',helper['helper_signature_sha256'])
        else:assert helper is None
        expect={'positive':None,'wrong_value':'fn leaf0','wrong_fuel':'fn f0'}
        if op=='add':expect['wrong_helper_width']='ensures result==i32_add'
        assert set(x['results'])==set(expect)
        pos=x['results']['positive'];assert pos['exit']==pos['errors']==0 and pos['verified']>0
        cases={}
        for n,marker in expect.items():
            r=x['results'][n];assert r['expected_bad_function']==marker
            if marker is not None:assert r['exit']==r['errors']==1 and r['verified']==pos['verified']-1
            source=path/op/'proof'/f'{op}_{n}.rs';log=source.with_suffix('.log')
            assert source.is_file() and log.is_file() and sha(log)==r['log_sha256']
            cases[n]={'verified':r['verified'],'errors':r['errors'],'exit':r['exit'],'source_sha256':sha(source),'raw_log_sha256':sha(log)}
        result[op]={'actual_helper':helper,'cases':cases,'emitted_part_sha256':x['emitted_part_sha256'],'native_runtime_source_sha256':x['native_runtime_source_sha256'],'ordinary_manifest_sha256':x['ordinary_manifest_sha256']}
    return result
def check_ordinary(path,proof):
    e=read(path/'ordinary-evidence.json');assert set(e['operators'])==set(OPS)
    cases={}
    for op in OPS:
        r=e['operators'][op];x=proof[op]
        assert r['exit']==0 and r['result_and_fuel_cases']==252
        for k in ('emitted_part_sha256','native_runtime_source_sha256','ordinary_manifest_sha256'):assert r[k]==x[k]
        assert r.get('actual_i32_add_helper')==x['actual_helper']
        cases[op]=r['result_and_fuel_cases']
    assert sum(cases.values())==1008
    return cases
def print_failure(runner,proofs,scratch,out,materials):
    candidates=[s for s in runner.steps if s['name']=='d-proof-i32']
    if len(candidates)!=1:return
    step=candidates[0];raw=scratch/'d-proof-i32.raw.log'
    if not raw.is_file() or step['exit']==0:return
    try:
        spec=spec_from_file_location('failure_receipt',materials/'failure-receipt.py');m=module_from_spec(spec);spec.loader.exec_module(m)
        encoded=m.diagnose(m.content(raw),proofs/'i32',step['exit'])
        assert len(('IGATA_I32_D_FAILURE '+encoded).encode())<=4096
        print('IGATA_I32_D_FAILURE '+encoded,flush=True)
        put(out/'compact-d-proof-failure.json',json.loads(encoded))
    except Exception as exc:
        receipt={'stage':'d-proof-i32','exit':step['exit'],'raw_log_sha256':sha(raw),'classification':'failure_observation_incomplete','observer_error_type':type(exc).__name__,'proof_stage_completed':False,'candidate_adopted':False}
        print('IGATA_I32_D_FAILURE '+json.dumps(receipt,sort_keys=True,separators=(',',':')),flush=True)
        put(out/'compact-d-proof-failure.json',receipt)
def projection_receipt(out,materials,proofs,pins):
    existing=out/'actual-add-overlay-erasure.json'
    if existing.exists():return read(existing)
    source=proofs/'i32/add/proof/add_positive.rs'
    if source.is_file() and not source.is_symlink() and source.stat().st_size<=25*1024**2:
        spec=spec_from_file_location('overlay_erasure',materials/'overlay-erasure.py');m=module_from_spec(spec);spec.loader.exec_module(m)
        assert m.PRIOR_ACTUAL_ADD_POSITIVE_SHA256==pins['prior_actual_add_positive_overlay_sha256']
        result=m.project(source.read_bytes())
    else:
        result={'fresh_actual_overlay_sha256':None,'exact_ghost_prefix_count':None,'erased_projection_sha256':None,'prior_observed_actual_overlay_sha256':pins['prior_actual_add_positive_overlay_sha256'],'erasure_matches_prior_observed_digest':False,'old_artifact_read':False,'old_projection_bytes_saved':False}
    put(existing,result)
    line='IGATA_I32_GHOST_ERASURE '+json.dumps(result,sort_keys=True,separators=(',',':'));assert len(line.encode())<=4096;print(line,flush=True)
    return result
def require_projection(projection,pins,source_hash):
    assert projection['exact_ghost_prefix_count']==1 and projection['erasure_matches_prior_observed_digest'] is True
    assert projection['prior_observed_actual_overlay_sha256']==projection['erased_projection_sha256']==pins['prior_actual_add_positive_overlay_sha256']
    assert projection['fresh_actual_overlay_sha256']==source_hash and projection['old_artifact_read'] is False and projection['old_projection_bytes_saved'] is False
def complete(out,identity,pins,steps,proof,ordinary):
    assert identity['candidate_tree']==pins['candidate_tree'] and identity['baseline_commit']==pins['remote_baseline'] and identity['lock_sha256']==LOCK_SHA and identity['candidate_adopted'] is False
    assert set(proof)==set(ordinary)==set(OPS) and sum(ordinary.values())==1008
    require_projection(read(out/'actual-add-overlay-erasure.json'),pins,proof['add']['cases']['positive']['source_sha256'])
    assert all(x['exit']==0 and x['guard'] is None for x in steps)
    names=[x['name'] for x in steps]
    assert names.count('candidate')==names.count('d-proof-i32')==names.count('d-ordinary-i32')==1
    assert names.index('candidate')<names.index('d-proof-i32')<names.index('d-ordinary-i32')
    assert 'reference' not in names and 'negative' not in names and not any(x.startswith('c-') or x in ('normalized-workloads','ordinary-fixture') for x in names)
    record={'status':'actual_i32_stage_complete_not_adopted','identity_sha256':sha(out/'identity.json'),'proof_evidence_sha256':sha(out/'proofs/i32/evidence.json'),'ordinary_evidence_sha256':sha(out/'proofs/i32/ordinary-evidence.json'),'proof_results':proof,'ordinary_cases':ordinary,'total_ordinary_cases':1008,'prior_partial_receipt_sha256':PRIOR_SHA,'prior_diagnosis_receipt_sha256':pins['prior_diagnosis_receipt_sha256'],'independent_c_bridge_evidence_sha256':pins['independent_c_bridge_evidence_sha256'],'actual_overlay_erasure_receipt_sha256':sha(out/'actual-add-overlay-erasure.json'),'prior_experiment_terminal_failure_preserved':True,'candidate_adopted':False,'timed':False,'unexecuted':['C source proof replay','C optimizer/temporal replay','large-workload normalization','shared single/split2 fixture replay','other eight D proof stages','other six D ordinary stages','aggregate formal or native runtime refinement','performance measurements','production source adoption']}
    put(out/'experiment-completion.json',record)
def main():
    p=argparse.ArgumentParser()
    for k in ('baseline-source','materials','scratch','out'):p.add_argument('--'+k,type=Path,required=True)
    a=p.parse_args();base=a.baseline_source.resolve();materials=a.materials.resolve();scratch=a.scratch.resolve();out=a.out.resolve()
    assert not scratch.exists();scratch.mkdir();out.mkdir(exist_ok=True)
    runner=Runner(scratch,out,[base,materials,scratch,out,os.environ.get('RUNNER_TEMP'),os.environ.get('GITHUB_WORKSPACE')]);proofs=scratch/'proof-results';failure=None
    try:
        assert runner.allowed(runner.start)
        pins=read(materials/'source-pins.json');manifest=read(materials/'materials-sha256.json')
        assert set(manifest)==MATERIALS and all(sha(materials/n)==h for n,h in manifest.items())
        assert sha(materials/'actual-partial-stage-receipt.json')==PRIOR_SHA
        assert sha(materials/'actual-diagnosis-stage-receipt.json')==pins['prior_diagnosis_receipt_sha256']
        diagnosis=read(materials/'actual-diagnosis-stage-receipt.json')
        prior_rows=diagnosis['exact_observer']['case_receipts'];assert len(prior_rows)==1 and prior_rows[0]['op']=='add' and prior_rows[0]['case']=='positive' and prior_rows[0]['solver_report_counts']==[[165,1]]
        assert prior_rows[0]['source_sha256']==pins['prior_actual_add_positive_overlay_sha256']
        assert diagnosis['exact_observer']['proof_stage_completed'] is False and diagnosis['artifact']['raw_contents_examined'] is False
        assert sha(materials/'ghost-source-prep-receipt.json')==pins['ghost_source_prep_receipt_sha256']
        assert sha(materials/'leaf-bridge.patch')==pins['ghost_delta_patch_sha256']
        prep=read(materials/'ghost-source-prep-receipt.json')
        assert prep['old_candidate_tree']==pins['prior_candidate_tree'] and prep['new_candidate_tree']==pins['candidate_tree'] and prep['single_changed_file']=='verification/verify_i32.py'
        assert prep['actual_runtime_and_compiler_source_unchanged'] is True and prep['requires_ensures_and_all_other_functions_unchanged'] is True and prep['proof_pass'] is False
        assert sha(materials/'independent-c-bridge-evidence.json')==pins['independent_c_bridge_evidence_sha256']
        c=read(materials/'independent-c-bridge-evidence.json');assert c['not_actual_emitted_artifact'] is True
        assert (c['positive']['verified'],c['positive']['errors'],c['positive']['exit'])==(185,0,0)
        neg=c['corrected_negative'];assert (neg['verified'],neg['errors'],neg['solver_exit'],neg['other_errors'],neg['extra_fixture_checks'])==(187,3,1,0,2)
        assert set(neg['intended_names'])=={'incorrect_raw_slots_fail_direct_contract','wrong_operand','wrong_width'} and c['initial_negative_attempt']['accepted'] is False

        prior=read(materials/'actual-partial-stage-receipt.json');assert prior['first_failed_stage']=='d-proof-i32' and prior['first_failed_exit']==1 and prior['bounded_artifact']['raw_contents_examined'] is False
        assert git(base,'rev-parse','HEAD')==pins['remote_baseline'] and git(base,'rev-parse','HEAD^{tree}')==pins['baseline_tree'] and not git(base,'status','--porcelain')
        assert sha(base/'Cargo.lock')==pins['source_hashes']['Cargo.lock']==LOCK_SHA
        candidate_patch=scratch/'candidate.patch'
        candidate_patch.write_bytes(base64.b64decode((materials/'candidate.patch.b64').read_bytes().replace(b'\n',b''),validate=True))
        assert sha(candidate_patch)==pins['patch_sha256']['candidate.patch']
        cand=scratch/'candidate-source';runner.run('candidate-worktree',['git','-C',base,'worktree','add','--detach',cand,pins['remote_baseline']],timeout=60)
        cand_rev=apply_and_commit(runner,cand,'candidate',candidate_patch,pins['candidate_tree'],pins['remote_baseline'],pins['normal_delta'])
        assert all(sha(cand/n)==h for n,h in pins['source_hashes'].items())
        assert sha(cand/'verification/verify_i32.py')==prep['new_verify_i32_sha256']
        env,venv,verus,flags=tools(runner,scratch,out,pins)
        runner.run('cargo-fetch',['cargo','fetch','--locked','--target','x86_64-unknown-linux-gnu'],cwd=base,env=env,timeout=180)
        B,br,bb=runner.build('candidate',cand,scratch/'target-candidate',cand_rev,pins['candidate_tree'],env,flags)
        identity={'baseline_commit':pins['remote_baseline'],'baseline_tree':pins['baseline_tree'],'candidate_commit':cand_rev,'candidate_tree':pins['candidate_tree'],'candidate_sha256':sha(B),'lock_sha256':LOCK_SHA,'candidate_adopted':False,'timed':False,'prior_run':prior['run_id'],'prior_job':prior['job_id'],'prior_diagnosis_run':diagnosis['run_id'],'prior_diagnosis_job':diagnosis['job_id']}
        put(out/'identity.json',identity)
        proofs.mkdir();v=cand/'verification';dest=proofs/'i32'
        # Exact original runner/argv and negative gates, no proof changes.
        runner.run('d-proof-i32',['python3','-B',v/'verify_i32.py','--igata-bin',B,'--verus',verus,'--semantics',v/'wasm_semantics.rs','--op','add','mul','and','rotl','--output',dest,'--timeout','180'],env=venv,timeout=850)
        projection=projection_receipt(out,materials,proofs,pins)
        proof=check_proof(dest,identity,pins)
        require_projection(projection,pins,proof['add']['cases']['positive']['source_sha256'])
        # Conditional only after actual proof runner and exact positive/negative identity gates.
        runner.run('d-ordinary-i32',['python3','-B',v/'check_ordinary_i32.py',dest],env={**env,'CARGO_NET_OFFLINE':'true'},timeout=300)
        ordinary=check_ordinary(dest,proof)
        assert sha(B)==identity['candidate_sha256'] and not git(cand,'status','--porcelain')
    except Exception as exc:
        failure=runner.redact(repr(exc));frame=traceback.extract_tb(exc.__traceback__)[-1]
        detail={'exception_type':type(exc).__name__,'file':Path(frame.filename).name,'line':frame.lineno,'last_completed_step':runner.steps[-1]['name'] if runner.steps else None}
        print('IGATA_I32_DIAGNOSIS_FAILURE '+json.dumps(detail,sort_keys=True,separators=(',',':')),flush=True)
        put(out/'failure.json',{'failure':failure,'detail':detail,'candidate_adopted':False})
        if proofs.exists() and 'pins' in locals():projection_receipt(out,materials,proofs,pins)
        print_failure(runner,proofs,scratch,out,materials)
    try:
        collect_proofs(runner,proofs,out)
        if failure is None:complete(out,identity,pins,runner.steps,proof,ordinary)
    except Exception as exc:
        failure=failure or runner.redact(repr(exc))
        if not (out/'failure.json').exists():put(out/'failure.json',{'failure':failure,'candidate_adopted':False})
    put(out/'resource-summary.json',{'initial':runner.start,'final':runner.observe(),'min_free_bytes':MIN_FREE,'min_ram_bytes':MIN_RAM,'max_growth_bytes':MAX_FS_GROWTH,'max_target_bytes':MAX_TARGET,'steps':runner.steps,'failure':failure,'candidate_adopted':False})
    files={f.relative_to(out).as_posix():sha(f) for f in sorted(out.rglob('*')) if f.is_file()}
    size=sum(f.stat().st_size for f in out.rglob('*') if f.is_file())
    put(out/'artifact-manifest.json',{'files':files,'bytes_before_manifest':size,'includes_compiler':False,'includes_small_actual_proof_inputs_and_sources':True})
    assert size+(out/'artifact-manifest.json').stat().st_size<=MAX_ARTIFACT
    if failure:raise RuntimeError(failure)
if __name__=='__main__':main()
