#!/usr/bin/env python3
"""One approved output-neutral SSA census; no actual timing, runtime, or production adoption."""
import argparse,base64,hashlib,json,os,shutil
from pathlib import Path
from guard import Runner,sha,put,command,git,LOCK_SHA,MOLD_SHA,MOLD_VERSION,RUST,CARGO,MIN_FREE,MIN_RAM,MAX_FS_GROWTH,MAX_TARGET,MAX_ARTIFACT,OOM_KEYS,oom_unchanged
from observer_gate import private_records,tree,digest,canonical,require
import re,time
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
    for k in ('IGATA_RESERVATION_PROBE','IGATA_RESERVATION_SMAPS','IGATA_SSA_CENSUS_DIR','CARGO_NET_OFFLINE','CARGO_TARGET_DIR'):env.pop(k,None)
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


MATERIALS={'observer.patch.b64','source-pins.json','input-pins.jsonl','guard.py','observer_gate.py','run.py','alias.wat','opaque.wat','invalid.wat','workflow.yml','README.md','synthetic.py','synthetic-receipt.json','success-report.py'}
NAMES=('mpy','qjs','graphviz','sqlite3','lua')
def cells():
    for n in NAMES:
        for policy in ('auto','1','4','9'):yield (n,'full-module',policy)
        yield (n,'entry-filtered','auto')
    for n in ('alias','opaque','invalid'):yield (n,'control','auto')
def compact(prefix,obj):
    s=prefix+json.dumps(obj,sort_keys=True,separators=(',',':'));require(len(s.encode())<=4096,'compact receipt bound');print(s,flush=True)
def key(cell):return '-'.join(cell)
def verify_cells(rows,identity):
    require([tuple(x['cell']) for x in rows]==list(cells()),'exact complete 28-cell order')
    full={}
    for row in rows:
        n,scope,policy=row['cell']
        require(row['compiler_sha256']==identity and row['guard_clear'] is True,'exact compiler/resource gate')
        expected=1 if n=='invalid' else 0
        require(row['exit']=={'A':expected,'B':expected},'actual child status')
        require(row['trees']['A']==row['trees']['B'],'whole tree mismatch')
        if n=='invalid':
            require(row['expected_validation_error'] is True and row['before']==row['trees']['A'] and row['raw_log_sha256']['A']==row['raw_log_sha256']['B'],'intended invalid/rollback rejection')
            continue
        size=row['trees']['A']['rust_bytes'];s=row['observer'];t=s['totals']
        require(row['trees']['A']['files']>0 and size>0 and t.get('old_bytes',0)<=size,'source coverage')
        require(t.get('admitted_regions',0)+sum(s['rejected_regions'].values())==t.get('regions',0),'region total')
        require(t.get('admitted_old_bytes',0)+t.get('net_bytes',0)==t.get('projected_bytes',0),'exact signed delta')
        require(row['hypothetical_rust_bytes']==size+t.get('net_bytes',0)>=0,'hypothetical byte total')
        if n=='alias':require(t.get('admitted_regions',0)>0 and t.get('old_add_nodes',0)>0,'actual valid admitted control')
        if n=='opaque':require(s['rejected_regions']['unsupported_expression']>0 and t.get('admitted_regions',0)>0 and t.get('boundary_unsupported',0)>0,'actual admitted and opaque-separated control')
        if scope=='full-module':
            value=(row['trees']['A'],s)
            if policy=='auto':full[n]=value
            else:require(value==full[n],'worker tree or observer mismatch')
    require(len(full)==5,'full workload coverage')
    return {'cells':28,'generation_processes':56,'all_valid_tree_pairs':27,'full_worker_pairs':20,'filtered_pairs':5,'valid_controls':2,'intended_invalid_pairs':1,'all_worker_observer_equal':True,'actual_output_neutral':True,'candidate_adopted':False,'hypothetical_only':True,'actual_performance_measured':False}
def summarize_workloads(rows,inputrows):
    workloads=[]
    for row in rows:
        n,scope,policy=row['cell']
        if scope=='control' or policy!='auto':continue
        b=inputrows[n,scope]['input_wasm_bytes'];current=row['trees']['A']['rust_bytes'];hyp=row['hypothetical_rust_bytes']
        workloads.append({'workload':n,'scope':scope,'input_bytes':b,'actual_rust_bytes':current,'hypothetical_rust_bytes':hyp,'actual_initial_30x_size_only':current<=30*b,'hypothetical_initial_30x_size_only':hyp<=30*b,'actual_long_10x_gap_bytes':max(0,current-10*b),'hypothetical_long_10x_gap_bytes':max(0,hyp-10*b),'closed_hypothetical_only':hyp<=10*b})
    return workloads

def one_cell(runner,cell,scratch,out,materials,inputs,inputrows,identity,bins,env):
    n,scope,policy=cell;name=key(cell)
    work=scratch/name;work.mkdir();private=work/'observer';private.mkdir()
    actual=inputs/(n+'.wasm') if scope!='control' else materials/(n+'.wat')
    args=[] if scope=='control' else inputrows[n,scope]['compile_args']
    args=[*args,*([] if policy=='auto' else ['--jobs',policy])]
    expected_exit=1 if n=='invalid' else 0
    trees={};statuses={};logs={};guard_clear=True;before=None;raw_validation=[]
    for arm in ('A','B'):
        branch=work/arm;branch.mkdir();project=branch/'project'
        if expected_exit:
            project.mkdir();(project/'unchanged-sentinel.txt').write_bytes(b'unchanged prior output\n')
            initial=tree(project)
            if before is None:before=initial
            else:require(initial==before,'pre-existing tree identity')
        extra_env={**env}
        if arm=='B':extra_env['IGATA_SSA_CENSUS_DIR']=str(private)
        else:extra_env.pop('IGATA_SSA_CENSUS_DIR',None)
        receipt,raw=runner.run(name+'-'+arm,[bins[arm],'compile',actual,'-o',project,*args],env=extra_env,timeout=120,expected_exit=expected_exit)
        trees[arm]=tree(project);statuses[arm]=receipt['exit'];logs[arm]=receipt['raw_log_sha256'];guard_clear &= receipt['guard'] is None
        if expected_exit:raw_validation.append(raw.read_bytes())
    row={'cell':list(cell),'compiler_sha256':identity,'tree_scope':'complete relative paths, entry types, modes, sizes and SHA256','trees':trees,'exit':statuses,'raw_log_sha256':logs,'guard_clear':guard_clear}
    require(trees['A']==trees['B'] and guard_clear and statuses=={'A':expected_exit,'B':expected_exit},'pair parity/resource/status gate')
    if expected_exit:
        # This fixed malformed core type is an intended validation error, not an arbitrary command failure.
        require(raw_validation[0]==raw_validation[1] and re.fullmatch(rb'igata: type mismatch: expected i32, found i64(?: \(at offset 0x[0-9a-f]+\))?\n',raw_validation[0]),'invalid control exact type rejection')
        require(trees['A']==before,'invalid output transaction')
        row.update(before=before,expected_validation_error=True)
    else:
        def sample():require(runner.allowed(runner.observe()) and time.monotonic()<runner.deadline,'private census resource/deadline gate')
        summary,bodies=private_records(private,sample);t=summary['totals'];size=trees['A']['rust_bytes']
        require(t.get('old_bytes',0)<=size and size+t.get('net_bytes',0)>=0,'source byte accounting')
        row.update(observer=summary,hypothetical_rust_bytes=size+t.get('net_bytes',0))
        if policy=='auto':
            path=out/(name+'-per-body.json');path.write_bytes(canonical(bodies)+b'\n')
            require(digest(bodies)==summary['body_sha256'],'canonical body digest')
            row['per_body_file_sha256']=sha(path)
        # Every observer body and region is counted; never expose private raw statement strings.
    # Only job-owned disposable output; exact metadata and numeric receipts already recorded.
    put(out/(name+'-cell.json'),row)
    shutil.rmtree(work)
    require(runner.allowed(runner.observe()) and time.monotonic()<runner.deadline,'post-cell resource/deadline guard')
    return row
def failure_fields(exc,stage):
    allowed={'run.py','observer_gate.py','guard.py'}
    frames=[];tb=exc.__traceback__
    while tb:
        p=Path(tb.tb_frame.f_code.co_filename).name
        if p in allowed:frames.append({'file':p,'line':tb.tb_lineno})
        tb=tb.tb_next
    return {'stage':stage,'class':type(exc).__name__,'source_locations':frames[-4:],'candidate_adopted':False,'status':'partial_or_unverified'}
def main():
    p=argparse.ArgumentParser()
    for x in ('baseline-source','materials','scratch','out'):p.add_argument('--'+x,type=Path,required=True)
    a=p.parse_args();base=a.baseline_source.resolve();materials=a.materials.resolve();scratch=a.scratch.resolve();out=a.out.resolve()
    require(not scratch.exists() and not out.exists(),'fresh isolated output');scratch.mkdir();out.mkdir()
    runner=Runner(scratch,out,[base,materials,scratch,out,os.environ.get('RUNNER_TEMP'),os.environ.get('GITHUB_WORKSPACE')])
    stage='setup';failed=False;rows=[]
    try:
        require(runner.allowed(runner.start),'initial guard')
        pins=read(materials/'source-pins.json');manifest=read(materials/'materials-sha256.json')
        require(set(manifest)==MATERIALS and all(sha(materials/x)==h for x,h in manifest.items()),'material identity')
        require(git(base,'rev-parse','HEAD')==pins['remote_baseline'] and git(base,'rev-parse','HEAD^{tree}')==pins['baseline_tree'] and not git(base,'status','--porcelain'),'immutable baseline')
        require(all(sha(base/x)==h for x,h in {**pins['baseline_source'],**pins['unchanged_source']}.items()),'baseline source pin')
        patch=scratch/'observer.patch';patch.write_bytes(base64.b64decode((materials/'observer.patch.b64').read_text().strip(),validate=True));require(sha(patch)==pins['patch_sha256'],'decoded exact observer patch')
        stage='observer-source';cand=scratch/'candidate-source'
        runner.run('observer-worktree',['git','-C',base,'worktree','add','--detach',cand,pins['remote_baseline']],timeout=60)
        rev=apply_and_commit(runner,cand,'observer',patch,pins['candidate_tree'],pins['remote_baseline'],pins['normal_delta'])
        require(all(sha(cand/x)==h for x,h in {**pins['candidate_source'],**pins['unchanged_source']}.items()),'observer source pin')
        require(sha(materials/'input-pins.jsonl')==pins['input_pins_sha256'] and all(sha(materials/x)==h for x,h in pins['control_inputs'].items()),'all input pins')
        inputrows={(x['workload'],x['scope']):x for x in (json.loads(line) for line in (materials/'input-pins.jsonl').read_text().splitlines())}
        require(set(inputrows)=={(n,s) for n in NAMES for s in ('full-module','entry-filtered')},'exact input inventory')
        stage='pinned-toolchain';env,flags=tools(runner,scratch,out,pins);inputs=scratch/'inputs';inputs.mkdir()
        for n in NAMES:
            f=pins['fixtures'][n];dest=inputs/(n+'.wasm')
            acquire(runner,'fetch-'+n,'https://raw.githubusercontent.com/'+f['path'],dest,f['sha256'])
            require(dest.stat().st_size==f['bytes'],'fixture size')
            for s in ('full-module','entry-filtered'):
                require(inputrows[n,s]['input_wasm_sha256']==f['sha256'] and inputrows[n,s]['input_wasm_bytes']==f['bytes'],'input duplicate pins')
        runner.run('cargo-fetch',['cargo','fetch','--locked','--target','x86_64-unknown-linux-gnu'],cwd=base,env=env,timeout=180)
        stage='compiler-build'
        A,_,aa=runner.build('reference',base,scratch/'target-reference',pins['remote_baseline'],pins['baseline_tree'],env,flags)
        B,_,bb=runner.build('observer',cand,scratch/'target-observer',rev,pins['candidate_tree'],env,flags)
        identity={'A':sha(A),'B':sha(B)};require(len(set(identity.values()))==2,'distinct actual compiler identities')
        put(out/'identity.json',{'compiler_sha256':identity,'reference':aa,'observer':bb,'candidate_adopted':False})
        compact('IGATA_SSA_CENSUS_COMPILERS ',{'compiler_sha256':identity,'trees':[pins['baseline_tree'],pins['candidate_tree']],'identity_sha256':sha(out/'identity.json'),'oom_counters':{k:runner.start[k] for k in OOM_KEYS}})
        for cell in cells():
            stage=key(cell)
            row=one_cell(runner,cell,scratch,out,materials,inputs,inputrows,identity,{'A':A,'B':B},env)
            rows.append(row)
            # Full-prefix checks: equality with existing auto cell, math/coverage/control invariants.
            if cell[2]!='auto':
                auto=next(x for x in rows if x['cell']==[cell[0],cell[1],'auto'])
                require(row['trees']==auto['trees'] and row['observer']==auto['observer'],'worker exact equality')
            if cell[0]!='invalid':
                t=row['observer']['totals'];require(t.get('admitted_old_bytes',0)+t.get('net_bytes',0)==t.get('projected_bytes',0),'signed byte accounting')
                if cell[0]=='alias':require(t.get('admitted_regions',0)>0 and t.get('old_add_nodes',0)>0,'actual alias admitted control')
                if cell[0]=='opaque':require(row['observer']['rejected_regions']['unsupported_expression']>0 and t.get('admitted_regions',0)>0 and t.get('boundary_unsupported',0)>0,'actual admitted and opaque-separated control')
            compact('IGATA_SSA_CENSUS_CELL ',{k:row[k] for k in ('cell','exit','guard_clear','compiler_sha256','trees','observer','hypothetical_rust_bytes') if k in row})
        stage='complete-cells';summary=verify_cells(rows,identity)
        require(not git(base,'status','--porcelain') and not git(cand,'status','--porcelain') and identity=={'A':sha(A),'B':sha(B)},'final source/compiler identity')
        workloads=summarize_workloads(rows,inputrows)
        final_obs=runner.observe();require(runner.allowed(final_obs) and oom_unchanged(runner.start,final_obs),'final OOM/resource gate')
        summary.update(oom_counter_guard=True,oom_counters={k:final_obs[k] for k in OOM_KEYS},compiler_sha256=identity,workloads=workloads,identity_sha256=sha(out/'identity.json'),cells_sha256=digest(rows))
        put(out/'completion.json',summary)
    except Exception as exc:
        failed=True;record=failure_fields(exc,stage)
        if runner.steps:record['last_step']={k:runner.steps[-1].get(k) for k in ('name','exit','raw_log_sha256')};record['guard']=bool(runner.steps[-1].get('guard'))
        put(out/'first-failure.json',record);compact('IGATA_SSA_CENSUS_FAILURE ',record)
    put(out/'resource-summary.json',{'initial':runner.start,'final':runner.observe(),'steps':runner.steps,'failure':failed,'candidate_adopted':False})
    files={f.relative_to(out).as_posix():sha(f) for f in sorted(out.rglob('*')) if f.is_file()}
    size=sum(f.stat().st_size for f in out.rglob('*') if f.is_file())
    put(out/'artifact-manifest.json',{'files':files,'bytes_before_manifest':size,'candidate_adopted':False})
    require(size+(out/'artifact-manifest.json').stat().st_size<=MAX_ARTIFACT and runner.allowed(runner.observe()) and not failed,'bounded complete artifact gate')
    compact('IGATA_SSA_CENSUS_VERIFIED ',{**{k:v for k,v in summary.items() if k!='workloads'},'completion_sha256':sha(out/'completion.json'),'workload_count':len(summary['workloads'])})
if __name__=='__main__':main()
