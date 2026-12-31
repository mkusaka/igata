#!/usr/bin/env python3
"""One approved public standard Hosted job; inert candidate source, no publishing."""
import argparse,hashlib,json,os,re,shutil,subprocess,traceback
from pathlib import Path
from guard import Runner,sha,put,command,git,LOCK_SHA,MOLD_SHA,MOLD_VERSION,RUST,CARGO,MIN_FREE,MIN_RAM,MAX_FS_GROWTH,MAX_TARGET,MAX_ARTIFACT
SEEDS=(20270112,20270113)
TEST_STAGES=(
    ('partition',['--lib','partition::classes_do_not_mix_or_create_empty_packages','--','--exact','--test-threads=1'],1),
    ('output',['--test','output','--','--test-threads=1'],5),
    ('runtime',['--test','runtime','--','--test-threads=1'],22),
    ('entry-local',['--test','run','entry_local_defaults_and_traps_survive_early_validator_release','--','--exact','--test-threads=1'],1),
    ('fuel',['--test','run','infinite_loop_hits_fuel_limit','--','--exact','--test-threads=1'],1),
    ('deadline',['--test','run','zero_deadline_traps_before_guest_initialization','--','--exact','--test-threads=1'],1),
)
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
def complete(out,identity,tests):
    for seed in SEEDS:
        c=json.loads((out/str(seed)/'completion.json').read_text())
        assert (c['rows'],c['pairs'],c['warmups'],c['strict_report_validator_sets'],c['output_tree_checks'])==(320,160,20,32,40)
    assert [(x['stage'],x['passed']) for x in tests]==[(n,k) for n,_,k in TEST_STAGES]
    assert all(x['failed']==x['ignored']==0 for x in tests)
    pos=json.loads((out/'baseline-witness.json').read_text());neg=json.loads((out/'negative-witness.json').read_text())
    assert pos['positive_pass'] and len(pos['rows'])==4 and all(x['oracle_matches'] for x in pos['rows'])
    assert neg['positive_oracle_rejected'] and neg['wrong_value_witness'] and neg['exit']==0 and neg['expected']=='[1]' and neg['actual']=='[0]'
    assert pos['binary_sha256']==identity['baseline_sha256'] and neg['binary_sha256']==identity['negative_sha256'] and pos['fixture_sha256']==neg['fixture_sha256']==identity['fixture_sha256']
    put(out/'experiment-completion.json',{'seeds':list(SEEDS),'timed_rows':640,'pairs':320,'warmups':40,'strict_report_validator_sets':64,'output_tree_checks':80,'ordinary_focused_tests':sum(x['passed'] for x in tests),'baseline_positive_exports':4,'intentional_wrong_value_rejected':True,'same_runner':True,'sample_exclusions':0,'candidate_adopted':False,'identity_sha256':sha(out/'identity.json'),'test_receipt_sha256':sha(out/'focused-tests.json'),'status':'experiment_complete_not_adopted'})
def main():
    p=argparse.ArgumentParser()
    for k in ('baseline-source','materials','scratch','out'):p.add_argument('--'+k,type=Path,required=True)
    args=p.parse_args();base=args.baseline_source.resolve();materials=args.materials.resolve();scratch=args.scratch.resolve();out=args.out.resolve()
    assert not scratch.exists();scratch.mkdir();out.mkdir(exist_ok=True)
    runner=Runner(scratch,out,[base,materials,scratch,out,os.environ.get('RUNNER_TEMP'),os.environ.get('GITHUB_WORKSPACE')]);failure=None
    try:
        assert runner.allowed(runner.start)
        pins=json.loads((materials/'source-pins.json').read_text());manifest=json.loads((materials/'materials-sha256.json').read_text())
        assert set(manifest)=={'driver.py','guard.py','run.py','witness.py','success-report.py','early-drop.patch','negative.patch','input-pins.jsonl','source-pins.json','workflow.yml'}
        for name,digest in manifest.items(): assert sha(materials/name)==digest,name
        assert git(base,'rev-parse','HEAD')==pins['remote_baseline'] and git(base,'rev-parse','HEAD^{tree}')==pins['baseline_tree'] and not git(base,'status','--porcelain')
        assert sha(base/'Cargo.lock')==pins['lock_sha256']==LOCK_SHA
        assert pins['seeds']==list(SEEDS) and sha(materials/'input-pins.jsonl')==pins['input_pin_digest']
        testtmp=scratch/'tests-tmp';testtmp.mkdir()
        env={**os.environ,'RUSTUP_TOOLCHAIN':'1.101.0','CARGO_INCREMENTAL':'0','CARGO_PROFILE_DEV_DEBUG':'0','RUSTFLAGS':'-C link-arg=-fuse-ld=mold','CARGO_BUILD_JOBS':'1','TMPDIR':str(testtmp),'PYTHONDONTWRITEBYTECODE':'1'}
        for k in ('IGATA_RESERVATION_PROBE','IGATA_RESERVATION_SMAPS','CARGO_NET_OFFLINE','CARGO_TARGET_DIR'):env.pop(k,None)
        assert command(['rustc','--version'],env=env)==RUST and command(['cargo','--version'],env=env)==CARGO
        assert 'host: x86_64-unknown-linux-gnu' in command(['rustc','-Vv'],env=env)
        mold=Path(shutil.which('mold',path=env['PATH']));assert sha(mold)==MOLD_SHA and command(['mold','--version'],env=env)==MOLD_VERSION
        flags={'cargo':'build --locked --offline --release --bin igata -j1','cargo_version':CARGO.removeprefix('cargo '),'rustc':RUST.removeprefix('rustc '),'mold':'3.1.0','incremental':0,'profile_dev_debug':0,'release':'thin LTO, one codegen unit','rustflags':env['RUSTFLAGS']}
        put(out/'toolchain.json',{'rustc_verbose':command(['rustc','-Vv'],env=env),'cargo':CARGO,'mold':MOLD_VERSION,'mold_binary_sha256':MOLD_SHA,'flags':flags,'runner_os':os.environ.get('RUNNER_OS'),'runner_arch':os.environ.get('RUNNER_ARCH'),'run_id':os.environ.get('GITHUB_RUN_ID'),'run_attempt':os.environ.get('GITHUB_RUN_ATTEMPT')})
        cand=scratch/'candidate-source'
        runner.run('candidate-worktree',['git','-C',base,'worktree','add','--detach',cand,pins['remote_baseline']],timeout=60)
        for name in ('early-drop.patch','negative.patch'):assert sha(materials/name)==pins['patch_sha256'][name]
        cand_rev=apply_and_commit(runner,cand,'candidate',materials/'early-drop.patch',pins['candidate_tree'],pins['remote_baseline'],pins['normal_source_delta'])
        inputs=scratch/'inputs';inputs.mkdir()
        for name,f in sorted(pins['fixtures'].items()):
            target=inputs/(name+'.wasm')
            runner.run('fetch-'+name,['curl','--fail','--silent','--show-error','--location','--retry','3','--max-time','120','--proto','=https','--proto-redir','=https','--tlsv1.2','https://raw.githubusercontent.com/'+f['path'],'-o',target],timeout=130)
            assert target.stat().st_size==f['bytes'] and sha(target)==f['sha256']
        assert set(pins['fixtures'])=={'mpy','qjs','graphviz','sqlite3','lua'}
        runner.run('cargo-fetch',['cargo','fetch','--locked','--target','x86_64-unknown-linux-gnu'],cwd=base,env=env,timeout=180)
        A,ar,aa=runner.build('reference',base,scratch/'target-reference',pins['remote_baseline'],pins['baseline_tree'],env,flags)
        B,br,bb=runner.build('candidate',cand,scratch/'target-candidate',cand_rev,pins['candidate_tree'],env,flags)
        assert aa['binary_sha256']!=bb['binary_sha256']
        tmp=scratch/'generated';tmp.mkdir()
        for seed in SEEDS:
            runner.run('seed-'+str(seed),['python3',materials/'driver.py','--seed',str(seed),'--source',cand,'--baseline-rev',pins['remote_baseline'],'--baseline-build-receipt',ar,'--candidate-build-receipt',br,'--baseline',A,'--candidate',B,'--inputs',inputs,'--receipt',materials/'input-pins.jsonl','--out',out/str(seed),'--tmp',tmp],env={**env,'CARGO_NET_OFFLINE':'true'},timeout=360)
        # These tests are independent of the timing gate; still run if measured metrics miss targets.
        tests=[]
        for name,selector,expected in TEST_STAGES:
            receipt,log=runner.run('test-'+name,['cargo','test','--locked','--offline','--release','-j1',*selector],cwd=cand,env={**env,'CARGO_NET_OFFLINE':'true','CARGO_TARGET_DIR':str(scratch/'target-candidate')},timeout=240,target_limit=scratch/'target-candidate')
            results=re.findall(r'test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored;',log.read_text(errors='replace'))
            assert len(results)==1;passed,failed,ignored=map(int,results[0])
            assert (passed,failed,ignored)==(expected,0,0),(name,passed,failed,ignored)
            tests.append({'stage':name,'passed':passed,'failed':failed,'ignored':ignored,'raw_log_sha256':receipt['raw_log_sha256']})
        put(out/'focused-tests.json',tests)
        assert sha(B)==bb['binary_sha256'] and not git(cand,'status','--porcelain')
        fixture=cand/'tests/guests/entry-local-init.wat'
        runenv={**env,'CARGO_NET_OFFLINE':'true'}
        runner.run('baseline-witness',['python3',materials/'witness.py','--mode','positive','--binary',A,'--fixture',fixture,'--out',out/'baseline-witness.json'],env=runenv,timeout=180)
        neg=scratch/'negative-source'
        runner.run('negative-worktree',['git','-C',cand,'worktree','add','--detach',neg,cand_rev],timeout=60)
        neg_rev=apply_and_commit(runner,neg,'negative',materials/'negative.patch',pins['negative_tree'],cand_rev,pins['negative_source_delta'])
        N,nr,nn=runner.build('negative',neg,scratch/'target-negative',neg_rev,pins['negative_tree'],env,flags)
        assert len({sha(A),sha(B),sha(N)})==3
        runner.run('negative-witness',['python3',materials/'witness.py','--mode','negative','--binary',N,'--fixture',fixture,'--out',out/'negative-witness.json'],env=runenv,timeout=180)
        assert all(not git(src,'status','--porcelain') for src in (base,cand,neg))
        identity={'baseline_commit':pins['remote_baseline'],'baseline_tree':pins['baseline_tree'],'candidate_commit':cand_rev,'candidate_tree':pins['candidate_tree'],'negative_commit':neg_rev,'negative_tree':pins['negative_tree'],'baseline_sha256':sha(A),'candidate_sha256':sha(B),'negative_sha256':sha(N),'lock_sha256':LOCK_SHA,'fixture_sha256':sha(fixture),'input_pins_sha256':sha(materials/'input-pins.jsonl'),'same_runner':True}
        put(out/'identity.json',identity)
        complete(out,identity,tests)
    except Exception as exc:
        failure=runner.redact(repr(exc))
        # Explicit bounded non-sensitive exception classification; raw redacted logs retained.
        frame=traceback.extract_tb(exc.__traceback__)[-1]
        detail={'exception_type':type(exc).__name__,'file':Path(frame.filename).name,'line':frame.lineno,'last_completed_step':runner.steps[-1]['name'] if runner.steps else None}
        print('IGATA_EARLY_DROP_FAILURE '+json.dumps(detail,sort_keys=True,separators=(',',':')),flush=True)
        if not (out/'failure.json').exists():put(out/'failure.json',{'failure':failure,'detail':detail,'candidate_adopted':False})
    for file in out.rglob('failure.json'):
        data=file.read_text();redacted=runner.redact(data)
        if redacted!=data:
            original=sha(file);value=json.loads(redacted);value['unredacted_original_sha256']=original;file.write_text(json.dumps(value,indent=2,sort_keys=True)+'\n')
    put(out/'resource-summary.json',{'initial':runner.start,'final':runner.observe(),'min_free_bytes':MIN_FREE,'min_ram_bytes':MIN_RAM,'max_growth_bytes':MAX_FS_GROWTH,'max_target_bytes':MAX_TARGET,'steps':runner.steps,'failure':failure,'candidate_adopted':False})
    files={f.relative_to(out).as_posix():sha(f) for f in sorted(out.rglob('*')) if f.is_file()}
    size=sum(f.stat().st_size for f in out.rglob('*') if f.is_file())
    put(out/'artifact-manifest.json',{'files':files,'bytes_before_manifest':size,'includes_compiler_or_generated_source':False})
    assert size+(out/'artifact-manifest.json').stat().st_size<=MAX_ARTIFACT
    if failure:raise RuntimeError(failure)
if __name__=='__main__':main()
