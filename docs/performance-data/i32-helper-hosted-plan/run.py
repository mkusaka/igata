#!/usr/bin/env python3
"""One scoped structural/proof experiment. No performance timing or adoption."""
import argparse, hashlib,json,os,re,shutil,traceback,time
from pathlib import Path
from guard import Runner,sha,put,command,git,LOCK_SHA,MOLD_SHA,MOLD_VERSION,RUST,CARGO,MIN_FREE,MIN_RAM,MAX_FS_GROWTH,MAX_TARGET,MAX_ARTIFACT

OPTIMIZER=('selector','comparison','take','take_bridge','emit_push','resolve','terminal')
TLA=('worker','worker_reply','wait_protocol')
D_PROOFS=('i32','countdown','typed-control','countdown-failure','countdown-failure-frame','downstream-chain','memory','memory-helpers','typed-scalar')
D_ORDINARY=('i32','countdown','typed-control','downstream-chain','memory','memory-helpers','typed-scalar')
MATERIALS={'candidate.patch','negative.patch','normalize.py','normalize-workloads.py','normalizer-synthetic-receipt.json','old-normalizer-precheck.json','ordinary-oracle.py','ordinary-shape-synthetic.json','guard.py','input-pins.jsonl','source-pins.json','run.py','success-report.py','workflow.yml','synthetic.py','synthetic-receipt.json','README.md'}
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
def c_proofs(runner,base,cand,neg,proofs,scratch,verus,venv):
    v=cand/'verification';source=proofs/'source-helper';source.mkdir()
    package=v/'experiments/i32_add_source'
    for name in ('prepare.py','helper_source_template.rs.in','verify_prepared_negative.py'):shutil.copyfile(package/name,source/name)
    for src,dst in ((base/'src/runtime.rs','base_runtime.rs'),(base/'src/lower/expressions.rs','base_expressions.rs'),(v/'wasm_semantics.rs','wasm_semantics.rs'),(v/'optimizer_pending.rs','optimizer_pending.rs')):
        shutil.copyfile(src,source/dst)
    shutil.copyfile(neg/'src/runtime.rs',scratch/'mutant-runtime.rs')
    runner.run('c-source-prepare',['python3','-B',source/'prepare.py',cand],cwd=source,env=venv,timeout=30)
    _,log=runner.run('c-source-positive',[verus,'--crate-type','lib','--num-threads','1','--no-cheating','--multiple-errors','10','positive.rs'],cwd=source,env=venv,timeout=150)
    assert re.findall(r'verification results:: (\d+) verified, (\d+) errors',log.read_text())==[('182','0')]
    runner.run('c-source-negative',['python3','-B',source/'verify_prepared_negative.py',verus],cwd=source,env=venv,timeout=180)
    negative=read(source/'negative_named_result.json')
    assert (negative['verified'],negative['errors'],negative['solver_exit'],negative['other_errors'])==(182,3,1,0)
    assert set(negative['intended_names'])=={'wrong_width','wrong_op','wrong_operand'}
    for name in OPTIMIZER:
        runner.run('c-optimizer-'+name,['python3','-B',v/f'verify_optimizer_{name}.py','--verus',verus,'--source',cand/'src/lower/expressions.rs','--out',proofs/f'optimizer-{name}','--timeout','120'],env=venv,timeout=1440)
    upstream=scratch/'tla-upstream'
    runner.run('c-tla-upstream',['python3','-B',v/'tla/prepare.py','--verus',verus,'--output',upstream,'--timeout','120'],env=venv,timeout=240)
    assert read(upstream/'upstream_evidence.json')['verified']==145
    # Preserve independent actual upstream receipt; each protocol rechecks its own copy.
    shutil.copyfile(upstream/'upstream_evidence.json',proofs/'upstream_evidence.json')
    for name in TLA:
        runner.run('c-tla-'+name,['python3','-B',v/f'tla/verify_{name}.py','--verus',verus,'--igata-root',cand,'--upstream-source',upstream,'--out',proofs/f'tla-{name}','--timeout','120'],env=venv,timeout=480)
def d_proofs(runner,cand,proofs,binary,verus,venv,env):
    v=cand/'verification';s=v/'wasm_semantics.rs'
    def verify(name,script,args,standard=True,timeout=960):
        base=['--igata-bin',binary,'--verus',verus] if standard else ['--verus',verus]
        runner.run('d-proof-'+name,['python3','-B',v/script,*base,*args,'--output',proofs/name,'--timeout','180'],env=venv,timeout=timeout)
    def ordinary(name,script,root=None,extra=()):
        runner.run('d-ordinary-'+name,['python3','-B',v/script,root or proofs/name,*extra],env={**env,'CARGO_NET_OFFLINE':'true'},timeout=360)
    verify('i32','verify_i32.py',['--semantics',s,'--op','add','mul','and','rotl'],timeout=1800)
    ordinary('i32','check_ordinary_i32.py')
    verify('countdown','verify_countdown.py',['--semantics',s])
    ordinary('countdown','check_ordinary_control.py',extra=('--case','countdown'))
    verify('typed-control','verify_typed_control_demo.py',['--semantics',s,'--branch-semantics',v/'wasm_branch_constants.rs'])
    ordinary('typed-control','check_ordinary_typed_control.py')
    verify('countdown-failure','verify_countdown_failure.py',['--artifact',proofs/'typed-control','--export-name','RepeatUntilZero'],standard=False)
    verify('countdown-failure-frame','verify_countdown_failure_frame.py',['--artifact',proofs/'typed-control','--failure-proof',proofs/'countdown-failure','--export-name','RepeatUntilZero'],standard=False)
    verify('downstream-chain','verify_downstream_chain.py',['--semantics',s],timeout=1440)
    ordinary('downstream-chain','check_ordinary_chain.py',proofs/'downstream-chain/chain')
    verify('memory','verify_memory.py',['--semantics',s],timeout=1440)
    ordinary('memory','check_ordinary_memory.py')
    verify('memory-helpers','verify_memory_helpers.py',[])
    ordinary('memory-helpers','check_ordinary_memory_helpers.py')
    verify('typed-scalar','verify_typed_scalar_demo.py',['--semantics',s],timeout=1440)
    ordinary('typed-scalar','check_ordinary_typed_scalar.py')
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
def complete(out,identity,pins,steps):
    normalized=read(out/'normalized/summary.json')
    assert normalized['actual_normalization'] is True and normalized['all_equivalent'] is True and normalized['timed'] is False
    assert normalized['pair_count']==10 and normalized['full_scope_count']==5 and len(normalized['pairs'])==10
    assert set((x['workload'],x['scope']) for x in normalized['pairs'])=={(n,s) for n in pins['fixtures'] for s in ('full-module','entry-filtered')}
    assert all(x['exact_structural_normalization'] and (x['expanded_calls']>0 or x['scope']=='entry-filtered') for x in normalized['pairs'])
    assert normalized['reference_sha256']==identity['baseline_sha256'] and normalized['candidate_sha256']==identity['candidate_sha256']
    assert normalized['raw_pair_sha256']==sha(out/'normalized/pairs.jsonl')
    ordinary=read(out/'ordinary/ordinary-receipt.json')
    assert ordinary['executables']=={'reference':identity['baseline_sha256'],'candidate':identity['candidate_sha256'],'negative':identity['negative_sha256']}
    rows=ordinary['ordinary_fixture_comparisons'];assert len(rows)==2 and all(x['cases_per_arm']==5328 and x['exact_fuel_trap_values']==6048 for x in rows)
    for i,r in enumerate(rows):assert r['actual_trace_sha256']==sha(out/f'ordinary/common-trace-{i*2}.txt')
    direct=ordinary['direct_helper_width_witness'];assert [(r['mode'],r['actual'],r['positive_oracle_matches'],r['exit']) for r in direct]==[('candidate',[1,0,4294967295],True,0),('negative',[4294967297,0,8589934591],False,0)]
    proofs=out/'proofs';negative=read(proofs/'source-helper/negative_named_result.json')
    assert (negative['verified'],negative['errors'],negative['solver_exit'],negative['other_errors'])==(182,3,1,0)
    assert set(negative['intended_names'])=={'wrong_width','wrong_op','wrong_operand'}
    helper=read(proofs/'source-helper/preparation.json')
    assert helper['helper_body_sha256']==pins['helper_body_sha256'] and helper['actual_helper_annotation_erasure_exact'] is True
    optimizer={}
    for name in OPTIMIZER:
        d=read(proofs/f'optimizer-{name}/evidence.json')
        assert d['source_pin']['commit']==identity['candidate_commit'] and d['source_sha256']==pins['source_hashes']['src/lower/expressions.rs']
        cases=d['cases'];assert 'positive' in cases and len(cases)>1
        optimizer[name]={k:v['verification'] for k,v in cases.items()}
        assert optimizer[name]['positive']['exit']==optimizer[name]['positive']['errors']==0
        assert all(v['exit']==1 and v['errors']>0 for k,v in optimizer[name].items() if k!='positive')
    tla={}
    for name in TLA:
        d=read(proofs/f'tla-{name}/{name}_evidence.json');assert d['igata_source_pin']['commit']==identity['candidate_commit'] and d['igata_source_pin']['files']['src/runtime.rs']['sha256']==pins['source_hashes']['src/runtime.rs'] and d['upstream']['verified']==145
        tla[name]={k:{v:x[v] for v in ('verified','errors','exit')} for k,x in d['cases'].items()}
        assert tla[name]['positive']['exit']==tla[name]['positive']['errors']==0 and all(v['exit']==1 and v['errors']>0 for k,v in tla[name].items() if k!='positive')
    def exact_helper(obj):
        assert obj and obj['helper_body_sha256']==pins['helper_body_sha256'] and obj['actual_generation_required'] is True
    i32=read(proofs/'i32/evidence.json');assert i32['igata_binary_sha256']==identity['candidate_sha256']
    assert set(i32['operators'])=={'add','mul','and','rotl'}
    exact_helper(i32['operators']['add']['actual_i32_add_helper']);assert all(i32['operators'][n].get('actual_i32_add_helper') is None for n in ('mul','and','rotl'))
    assert i32['operators']['add']['results']['wrong_helper_width']['exit']==1 and i32['operators']['add']['results']['wrong_helper_width']['errors']==1
    countdown=read(proofs/'countdown/evidence.json');assert countdown['igata_binary_sha256']==identity['candidate_sha256'];exact_helper(countdown['actual_i32_add_helper'])
    typed=read(proofs/'typed-control/evidence.json');assert typed['status']=='verified_named_typed_control_artifact' and typed['compiler_sha256']==identity['candidate_sha256']
    hits=[r for r in typed['functions'] if r['export']=='RepeatUntilZero'];assert len(hits)==1;exact_helper(hits[0]['actual_i32_add_helper'])
    d_results={}
    def proof_counts(value):
        if isinstance(value,dict):
            if all(type(value.get(k)) is int for k in ('verified','errors','exit')):
                return [[value[k] for k in ('verified','errors','exit')]]
            return [r for v in value.values() for r in proof_counts(v)]
        if isinstance(value,list):return [r for v in value for r in proof_counts(v)]
        return []
    for name in D_PROOFS:
        p=proofs/name/'evidence.json';e=read(p)
        h=e['identifier']['compiler_sha256'] if name=='downstream-chain' else e.get('compiler_sha256',e.get('igata_binary_sha256'))
        assert h==identity['candidate_sha256']
        vals=proof_counts(e)
        assert vals and all(v>=0 and er>=0 and ex in (0,1) and (er==0)==(ex==0) for v,er,ex in vals)
        d_results[name]={'evidence_sha256':sha(p),'proof_result_counts':vals}

    d_ordinary={}
    for name in D_ORDINARY:
        path=proofs/name/('chain/ordinary-evidence.json' if name=='downstream-chain' else 'ordinary-evidence.json')
        r=read(path);assert r.get('exit',0)==0
        d_ordinary[name]={'receipt_sha256':sha(path)}
        for field in ('total_cases','result_and_fuel_cases','cases','roundtrip_and_window_cases'):
            if type(r.get(field)) is int:d_ordinary[name]['cases']=r[field];break
    i32ordinary=read(proofs/'i32/ordinary-evidence.json');assert set(i32ordinary['operators'])=={'add','mul','and','rotl'} and all(r['exit']==0 and r['result_and_fuel_cases']==252 for r in i32ordinary['operators'].values())
    assert all(x['exit']==0 and x['guard'] is None for x in steps)
    expected={'c-source-prepare','c-source-positive','c-source-negative','c-tla-upstream','reference','candidate','negative','normalized-workloads','ordinary-fixture'}|{'c-optimizer-'+x for x in OPTIMIZER}|{'c-tla-'+x for x in TLA}|{'d-proof-'+x for x in D_PROOFS}|{'d-ordinary-'+x for x in D_ORDINARY}
    assert expected<=set(x['name'] for x in steps)
    put(out/'experiment-completion.json',{'status':'actual_structural_experiment_complete_not_adopted','candidate_adopted':False,'timed':False,'source_size_only':True,'identity_sha256':sha(out/'identity.json'),'normalized_summary_sha256':sha(out/'normalized/summary.json'),'ordinary_receipt_sha256':sha(out/'ordinary/ordinary-receipt.json'),'normalized_pairs':10,'ordinary_cases_per_arm_per_layout':5328,'ordinary_layouts':2,'exact_fuel_trap_values_per_layout':6048,'actual_width_mutant_rejected':True,'c_source_positive':182,'c_source_named_negative':3,'optimizer':optimizer,'tla':tla,'d_proof_stages':list(D_PROOFS),'d_ordinary_stages':list(D_ORDINARY),'d_proof_results':d_results,'d_ordinary_results':d_ordinary,'i32_actual_ordinary_cases':1008,'unexecuted':['full aggregate formal proof','Kani','optional typed-scalar sidecar','performance timing','runtime performance','compile-time performance','native ASM measurement','general sharded or whole-program proof']})
def main():
    p=argparse.ArgumentParser()
    for k in ('baseline-source','materials','scratch','out'):p.add_argument('--'+k,type=Path,required=True)
    args=p.parse_args();base=args.baseline_source.resolve();materials=args.materials.resolve();scratch=args.scratch.resolve();out=args.out.resolve()
    assert not scratch.exists();scratch.mkdir();out.mkdir(exist_ok=True)
    runner=Runner(scratch,out,[base,materials,scratch,out,os.environ.get('RUNNER_TEMP'),os.environ.get('GITHUB_WORKSPACE')]);proofs=scratch/'proof-results';failure=None
    try:
        assert runner.allowed(runner.start)
        pins=read(materials/'source-pins.json');manifest=read(materials/'materials-sha256.json')
        assert set(manifest)==MATERIALS
        for name,digest in manifest.items():assert sha(materials/name)==digest,name
        assert git(base,'rev-parse','HEAD')==pins['remote_baseline'] and git(base,'rev-parse','HEAD^{tree}')==pins['baseline_tree'] and not git(base,'status','--porcelain')
        assert sha(base/'Cargo.lock')==pins['source_hashes']['Cargo.lock']==LOCK_SHA
        for name,digest in pins['patch_sha256'].items():assert sha(materials/name)==digest
        assert sha(materials/'input-pins.jsonl')==pins['input_pins_sha256']
        cand=scratch/'candidate-source'
        runner.run('candidate-worktree',['git','-C',base,'worktree','add','--detach',cand,pins['remote_baseline']],timeout=60)
        cand_rev=apply_and_commit(runner,cand,'candidate',materials/'candidate.patch',pins['candidate_tree'],pins['remote_baseline'],pins['normal_delta'])
        assert all(sha(cand/name)==digest for name,digest in pins['source_hashes'].items())
        neg=scratch/'negative-source'
        runner.run('negative-worktree',['git','-C',cand,'worktree','add','--detach',neg,cand_rev],timeout=60)
        neg_rev=apply_and_commit(runner,neg,'negative',materials/'negative.patch',pins['negative_tree'],cand_rev,pins['negative_delta'])
        env,venv,verus,flags=tools(runner,scratch,out,pins)
        proofs.mkdir();c_proofs(runner,base,cand,neg,proofs,scratch,verus,venv)
        inputs=scratch/'inputs';inputs.mkdir()
        for name,f in sorted(pins['fixtures'].items()):
            target=inputs/(name+'.wasm')
            acquire(runner,'fetch-'+name,'https://raw.githubusercontent.com/'+f['path'],target,f['sha256'])
            assert target.stat().st_size==f['bytes']
        runner.run('cargo-fetch',['cargo','fetch','--locked','--target','x86_64-unknown-linux-gnu'],cwd=base,env=env,timeout=180)
        A,ar,aa=runner.build('reference',base,scratch/'target-reference',pins['remote_baseline'],pins['baseline_tree'],env,flags)
        B,br,bb=runner.build('candidate',cand,scratch/'target-candidate',cand_rev,pins['candidate_tree'],env,flags)
        N,nr,nn=runner.build('negative',neg,scratch/'target-negative',neg_rev,pins['negative_tree'],env,flags)
        assert len({sha(A),sha(B),sha(N)})==3
        identity={'baseline_commit':pins['remote_baseline'],'baseline_tree':pins['baseline_tree'],'candidate_commit':cand_rev,'candidate_tree':pins['candidate_tree'],'negative_commit':neg_rev,'negative_tree':pins['negative_tree'],'baseline_sha256':sha(A),'candidate_sha256':sha(B),'negative_sha256':sha(N),'lock_sha256':LOCK_SHA,'input_pins_sha256':sha(materials/'input-pins.jsonl'),'same_runner':True,'timed':False}
        put(out/'identity.json',identity)
        tmp=scratch/'generated';tmp.mkdir()
        runner.run('normalized-workloads',['python3','-B',materials/'normalize-workloads.py','--reference',A,'--candidate',B,'--inputs',inputs,'--receipt',materials/'input-pins.jsonl','--scratch',tmp,'--out',out/'normalized'],env={**env,'CARGO_NET_OFFLINE':'true'},timeout=1200)
        runner.run('ordinary-fixture',['python3','-B',materials/'ordinary-oracle.py','--reference',A,'--candidate',B,'--negative',N,'--fixtures',cand/'tests/fixtures','--normalizer-dir',materials,'--out',out/'ordinary','--scratch',scratch/'ordinary-run'],env={**env,'CARGO_NET_OFFLINE':'true'},timeout=1500)
        d_proofs(runner,cand,proofs,B,verus,venv,env)
        assert all(not git(src,'status','--porcelain') for src in (base,cand,neg))
        assert (sha(A),sha(B),sha(N))==(identity['baseline_sha256'],identity['candidate_sha256'],identity['negative_sha256'])
    except Exception as exc:
        failure=runner.redact(repr(exc));frame=traceback.extract_tb(exc.__traceback__)[-1]
        detail={'exception_type':type(exc).__name__,'file':Path(frame.filename).name,'line':frame.lineno,'last_completed_step':runner.steps[-1]['name'] if runner.steps else None}
        print('IGATA_I32_HELPER_FAILURE '+json.dumps(detail,sort_keys=True,separators=(',',':')),flush=True)
        if not (out/'failure.json').exists():put(out/'failure.json',{'failure':failure,'detail':detail,'candidate_adopted':False})
    try:
        collect_proofs(runner,proofs,out)
        if failure is None:complete(out,identity,pins,runner.steps)
    except Exception as exc:
        failure=failure or runner.redact(repr(exc))
        if not (out/'failure.json').exists():put(out/'failure.json',{'failure':failure,'candidate_adopted':False})
    put(out/'resource-summary.json',{'initial':runner.start,'final':runner.observe(),'min_free_bytes':MIN_FREE,'min_ram_bytes':MIN_RAM,'max_growth_bytes':MAX_FS_GROWTH,'max_target_bytes':MAX_TARGET,'steps':runner.steps,'failure':failure,'candidate_adopted':False})
    files={f.relative_to(out).as_posix():sha(f) for f in sorted(out.rglob('*')) if f.is_file()}
    size=sum(f.stat().st_size for f in out.rglob('*') if f.is_file())
    put(out/'artifact-manifest.json',{'files':files,'bytes_before_manifest':size,'includes_compiler_or_large_workload_generated_source':False,'includes_small_actual_proof_inputs_and_sources':True})
    assert size+(out/'artifact-manifest.json').stat().st_size<=MAX_ARTIFACT
    if failure:raise RuntimeError(failure)
if __name__=='__main__':main()
