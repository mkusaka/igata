#!/usr/bin/env python3
"""One approved standard G/R performance experiment; no production adoption or Kani."""
import argparse,base64,hashlib,json,os,shutil
from pathlib import Path
from guard import Runner,sha,put,command,git,LOCK_SHA,MOLD_SHA,MOLD_VERSION,RUST,CARGO,MIN_FREE,MIN_RAM,MAX_FS_GROWTH,MAX_TARGET,MAX_ARTIFACT
from gr_gate import check_generation,check_runtime,check_ordinary,check_filtered
import stage_report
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
    flags={'cargo':'build --locked --offline --release --bin igata -j1','cargo_version':CARGO.removeprefix('cargo '),'rustc':RUST.removeprefix('rustc '),'mold':'3.1.0','incremental':0,'profile_dev_debug':0,'release':'thin LTO, one codegen unit','rustflags':env['RUSTFLAGS']}
    put(out/'toolchain.json',{'rustc_verbose':command(['rustc','-Vv'],env=env),'cargo':CARGO,'mold':MOLD_VERSION,'mold_binary_sha256':MOLD_SHA,'flags':flags,'runner_os':os.environ.get('RUNNER_OS'),'runner_arch':os.environ.get('RUNNER_ARCH'),'run_id':os.environ.get('GITHUB_RUN_ID'),'run_attempt':os.environ.get('GITHUB_RUN_ATTEMPT')})
    return env,flags

MATERIALS={'candidate.patch.b64','source-pins.json','ghost-source-prep-receipt.json','actual-ghost-bridge-success-receipt.json','actual-residual-8-6-success-receipt.json','i32-helper-normal-performance-source-pins.json','i32-helper-normal-performance-scope-plan.md','normalize.py','normalize-workloads.py','ordinary-oracle.py','ordinary-positive.py','input-pins.jsonl','guard.py','run.py','generation.py','runtime.py','filtered.py','helper-heavy.wat','helper-heavy.rs','gr_gate.py','synthetic-gr.py','synthetic-gr-receipt.json','success-report.py','workflow.yml','stage_report.py','synthetic-driver.py'}
def compact(prefix,obj):
    s=prefix+json.dumps(obj,sort_keys=True,separators=(',',':'));assert len(s.encode())<=4096;print(s,flush=True)
def main():
    p=argparse.ArgumentParser()
    for k in ('baseline-source','materials','scratch','out'):p.add_argument('--'+k,type=Path,required=True)
    a=p.parse_args();base=a.baseline_source.resolve();materials=a.materials.resolve();scratch=a.scratch.resolve();out=a.out.resolve()
    assert not scratch.exists() and not out.exists();scratch.mkdir();out.mkdir()
    runner=Runner(scratch,out,[base,materials,scratch,out,os.environ.get('RUNNER_TEMP'),os.environ.get('GITHUB_WORKSPACE')])
    stage='setup';completed=[];failure=False
    try:
        assert runner.allowed(runner.start)
        pins=read(materials/'source-pins.json');plan=read(materials/'i32-helper-normal-performance-source-pins.json');manifest=read(materials/'materials-sha256.json')
        assert set(manifest)==MATERIALS and all(sha(materials/n)==h for n,h in manifest.items())
        assert sha(materials/'actual-ghost-bridge-success-receipt.json')=='cb980fb3fa47e806a78c755c4d9941c36d50a4a6b636a3160fdf4a7fd8231d4f'
        assert sha(materials/'actual-residual-8-6-success-receipt.json')=='5aa4c84c7d40aea5708086012550388bb7d86a68a045ab45fb561b55c8e59ad6'
        assert git(base,'rev-parse','HEAD')==pins['remote_baseline'] and git(base,'rev-parse','HEAD^{tree}')==pins['baseline_tree'] and not git(base,'status','--porcelain')
        assert sha(base/'Cargo.lock')==pins['source_hashes']['Cargo.lock']==LOCK_SHA
        patch=scratch/'candidate.patch';patch.write_bytes(base64.b64decode((materials/'candidate.patch.b64').read_text().strip(),validate=True))
        assert sha(patch)==plan['candidate_decoded_patch_sha256']==pins['patch_sha256']['candidate.patch']
        cand=scratch/'candidate-source';runner.run('candidate-worktree',['git','-C',base,'worktree','add','--detach',cand,pins['remote_baseline']],timeout=60)
        rev=apply_and_commit(runner,cand,'candidate',patch,pins['candidate_tree'],pins['remote_baseline'],pins['normal_delta'])
        assert git(cand,'rev-parse','HEAD^{tree}')==plan['candidate_tree']=='fbedfd356fcd6b3c8da325a58c6e0d7cc2bc6a43889e43289119d11ec2b576d0'
        assert all(sha(cand/n)==h for n,h in pins['source_hashes'].items())
        for n,h in plan['harness_sha256_unchanged_by_ghost_delta'].items():
            assert sha(cand/n)==h
            if n.startswith('scripts/') or n=='tests/fixtures/mix.wat':assert sha(base/n)==h
        assert all(sha(materials/n)==h for n,h in plan['normalization_material_sha256'].items())
        assert sha(materials/'input-pins.jsonl')==pins['input_pins_sha256']
        inputrows={(x['workload'],x['scope']):x for x in (json.loads(l) for l in (materials/'input-pins.jsonl').read_text().splitlines())}
        assert len(inputrows)==10
        env,flags=tools(runner,scratch,out,pins)
        inputs=scratch/'inputs';inputs.mkdir()
        for name,f in sorted(pins['fixtures'].items()):
            input=inputs/(name+'.wasm')
            acquire(runner,'fetch-'+name,'https://raw.githubusercontent.com/'+f['path'],input,f['sha256'])
            assert input.stat().st_size==f['bytes']
        runner.run('cargo-fetch',['cargo','fetch','--locked','--target','x86_64-unknown-linux-gnu'],cwd=base,env=env,timeout=180)
        # Isolated pinned wheel for runtime assembly/comparison prepared before timing; no Kani/Verus solver.
        venv=scratch/'runtime-venv';runner.run('runtime-venv',['python3','-m','venv',venv],timeout=120)
        vp=venv/'bin/python';runner.run('runtime-wheel',[vp,'-m','pip','install','--disable-pip-version-check','--require-hashes','--only-binary=:all:','-r',cand/'scripts/wasmtime-linux-x64.txt'],timeout=240)
        assert command([vp,'-c','import importlib.metadata; print(importlib.metadata.version("wasmtime"))'])=='51.0.0'
        stage='compiler-build'
        A,ar,aa=runner.build('reference',base,scratch/'target-reference',pins['remote_baseline'],pins['baseline_tree'],env,flags)
        B,br,bb=runner.build('candidate',cand,scratch/'target-candidate',rev,pins['candidate_tree'],env,flags)
        identity={'A':sha(A),'B':sha(B)};assert len(set(identity.values()))==2
        put(out/'identity.json',{'compiler_sha256':identity,'baseline_commit':pins['remote_baseline'],'baseline_tree':pins['baseline_tree'],'candidate_commit':rev,'candidate_tree':pins['candidate_tree'],'lock_sha256':LOCK_SHA,'candidate_adopted':False})
        stage_report.compilers(identity,out/'identity.json',(aa,bb))
        off={**env,'CARGO_NET_OFFLINE':'true'}
        stage='structural-preflight';sn=scratch/'structural-scratch';sn.mkdir()
        runner.run(stage,['python3','-B',materials/'normalize-workloads.py','--reference',A,'--candidate',B,'--inputs',inputs,'--receipt',materials/'input-pins.jsonl','--scratch',sn,'--out',out/'structural'],env=off,timeout=900)
        pre=read(out/'structural/summary.json');assert pre['reference_sha256']==identity['A'] and pre['candidate_sha256']==identity['B'] and pre['pair_count']==10 and pre['full_scope_count']==5 and pre['all_equivalent'] is True
        assert pre['raw_pair_sha256']==sha(out/'structural/pairs.jsonl')
        completed.append(stage)
        stage_report.structural(pre,out/'structural/summary.json')
        stage='ordinary-positive'
        runner.run(stage,['python3','-B',materials/'ordinary-positive.py','--reference',A,'--candidate',B,'--fixtures',cand/'tests/fixtures','--normalizer-dir',materials,'--scratch',scratch/'ordinary-scratch','--out',out/'ordinary'],env=off,timeout=900)
        ordinary=check_ordinary(out/'ordinary',identity);put(out/'ordinary-gate.json',ordinary);completed.append(stage)
        stage_report.ordinary(ordinary,out/'ordinary-gate.json')
        # Job-owned fresh disposable test build outputs only; strict semantic receipt and logs already durable.
        shutil.rmtree(scratch/'ordinary-scratch')
        gens=[];tmp=scratch/'generation-scratch';tmp.mkdir()
        for seed in (20270108,20270109):
            stage='generation-'+str(seed);dest=out/str(seed)
            runner.run(stage,['python3','-B',materials/'generation.py','--seed',str(seed),'--source',cand,'--baseline-rev',pins['remote_baseline'],'--baseline-build-receipt',ar,'--candidate-build-receipt',br,'--baseline',A,'--candidate',B,'--inputs',inputs,'--receipt',materials/'input-pins.jsonl','--out',dest,'--tmp',tmp],env=off,timeout=1200)
            gate=check_generation(dest,seed,inputrows,identity);gens.append(gate);put(dest/'strict-gate.json',gate);completed.append(stage)
            stage_report.generation(gate,dest/'strict-gate.json')
        stage='guest-runtime-build'
        runner.run(stage,[vp,'-B',materials/'runtime.py','--base',base,'--materials',materials,'--reference',A,'--candidate',B,'--scratch',scratch/'runtime-scratch','--out',out/'runtime'],env=off,timeout=2400)
        runtime=check_runtime(out/'runtime',identity);put(out/'runtime-gate.json',runtime);completed.append(stage)
        stage_report.runtime(runtime,out/'runtime-gate.json',out/'runtime')
        stage='filtered-ordinary-build'
        runner.run(stage,['python3','-B',materials/'filtered.py','--base',base,'--materials',materials,'--reference',A,'--candidate',B,'--inputs',inputs,'--scratch',scratch/'filtered-scratch','--out',out/'filtered'],env=off,timeout=1200)
        filtered=check_filtered(out/'filtered',identity,inputrows);put(out/'filtered-gate.json',filtered);completed.append(stage)
        stage_report.filtered(filtered,out/'filtered-gate.json',out/'filtered')
        stage='completion'
        assert not git(base,'status','--porcelain') and not git(cand,'status','--porcelain')
        assert identity=={'A':sha(A),'B':sha(B)} and runner.allowed(runner.observe())
        assert completed==['structural-preflight','ordinary-positive','generation-20270108','generation-20270109','guest-runtime-build','filtered-ordinary-build']
        summary={'status':'actual_normal_GR_complete_not_adopted','identity':identity,'generation_rows':640,'generation_pairs':320,'structural_cells':32,'initial_all_full_medians_both_windows':all(x['initial_all_full_medians'] for x in gens),'long_all_full_medians_both_windows':all(x['long_all_full_medians'] for x in gens),'generation_paired_time_gate_both_windows':all(x['time_gate_all'] for x in gens),'ordinary':ordinary,'runtime_build_gate':runtime['all_build_gate'],'runtime_regression_gate':runtime['all_runtime_gate'],'filtered':filtered,'P04_isolation_measured':False,'candidate_adopted':False,'timed':True,'completed':completed,'identity_sha256':sha(out/'identity.json')}
        put(out/'GR-completion.json',summary)
    except Exception as exc:
        failure=True
        record={'stage':stage,**stage_report.failure_fields(exc,materials),'completed':completed,'candidate_adopted':False,'status':'actual_GR_scope_unverified_or_partial'}
        if runner.steps:
            record['last_process']={k:runner.steps[-1].get(k) for k in ('name','exit','raw_log_sha256')}
            record['guard']=bool(runner.steps[-1].get('guard'))
        put(out/'first-failure.json',record);compact('IGATA_I32_GR_FAILURE ',record)
    put(out/'resource-summary.json',{'initial':runner.start,'final':runner.observe(),'steps':runner.steps,'failure':failure,'candidate_adopted':False})
    files={f.relative_to(out).as_posix():sha(f) for f in sorted(out.rglob('*')) if f.is_file()}
    size=sum(f.stat().st_size for f in out.rglob('*') if f.is_file())
    put(out/'artifact-manifest.json',{'files':files,'bytes_before_manifest':size,'candidate_adopted':False})
    assert size+(out/'artifact-manifest.json').stat().st_size<=MAX_ARTIFACT
    assert runner.allowed(runner.observe()) and not failure
if __name__=='__main__':main()
