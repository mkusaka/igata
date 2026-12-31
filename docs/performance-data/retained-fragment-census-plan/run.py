#!/usr/bin/env python3
"""One approved output-neutral retained fragment census; no actual timing, runtime, or production adoption."""
import argparse,base64,hashlib,json,os,shutil
from pathlib import Path
from guard import Runner,sha,put,command,git,LOCK_SHA,MOLD_SHA,MOLD_VERSION,RUST,CARGO,MIN_FREE,MIN_RAM,MAX_FS_GROWTH,MAX_TARGET,MAX_ARTIFACT,OOM_KEYS,oom_unchanged
from retention_gate import valid_records,invalid_records,summarize_batches,tree,digest,canonical,require,load_json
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
    for k in ('IGATA_RESERVATION_PROBE','IGATA_RESERVATION_SMAPS','IGATA_SSA_CENSUS_DIR','IGATA_RETENTION_CENSUS_DIR','CARGO_NET_OFFLINE','CARGO_TARGET_DIR'):env.pop(k,None)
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



MATERIALS={'observer.patch.b64','source-pins.json','input-pins.jsonl','controls.json','guard.py','retention_gate.py','run.py','success-report.py','synthetic.py','synthetic-receipt.json','workflow.yml','README.md'}
NAMES=('mpy','qjs','graphviz','sqlite3','lua')
def cells():
    for n in NAMES:
        for policy in ('auto','1','4','9'):yield (n,'full-module',policy)
        yield (n,'entry-filtered','auto')
    for n in ('valid','invalid'):
        for policy in ('1','4'):yield (n,'control',policy)
    yield ('unrelated','control','auto')
def key(c):return '-'.join(c)
def compact(prefix,obj):
    line=prefix+json.dumps(obj,sort_keys=True,separators=(',',':'));require(len(line.encode())<=4096,'compact receipt bound');print(line,flush=True)
def verify_cells(rows,identity):
    require([tuple(x['cell']) for x in rows]==list(cells()),'exact complete 30-cell order')
    full={};valid_control=None;invalid_log=None
    for row in rows:
        n,scope,policy=row['cell'];expected=1 if n in ('invalid','unrelated') else 0
        require(row['compiler_sha256']==identity and row['guard_clear'] is True and row['exit']=={'A':expected,'B':expected} and row['trees']['A']==row['trees']['B'],'pair identity/status/guard/tree')
        if expected:
            require(row['before']==row['trees']['A'] and row['raw_log_sha256']['A']==row['raw_log_sha256']['B'] and row['intended_error'] is True,'exact error and rollback')
            if n=='invalid':
                obs=row['error_observer']
                require(obs['attempted']==([0] if policy=='1' else [0,1]) and obs['errors']==([0] if policy=='1' else [0,1]) and (obs['workers']==1 if policy=='1' else obs['workers']>=2),'exact first error and actual worker branch')
                if invalid_log is None:invalid_log=row['raw_log_sha256']['A']
                else:require(row['raw_log_sha256']['A']==invalid_log,'serial/parallel same first error')
            else:require(row['observer_absent'] is True,'unrelated rejection precedes lowering')
            continue
        require(row['trees']['A']['files']>0 and row['trees']['A']['rust_bytes']>0,'valid generated source')
        t=row['observer']['totals']
        require(t['bodies']==row['observer']['header']['bodies'] and t['serial_batches']+t['parallel_batches']==t['batches'],'complete numeric batch accounting')
        require(t['payload_cap_total']>=t['payload_len_total'] and t['slack_total']==t['payload_cap_total']-t['payload_len_total'],'capacity arithmetic')
        if n=='valid':
            require(t['bodies']==2 and t['batches']==1 and (t['serial_batches']==1 if policy=='1' else t['parallel_batches']==1),'actual valid worker branch')
            if valid_control is None:valid_control=row['trees']['A']
            else:require(row['trees']['A']==valid_control,'valid control worker tree parity')
        if scope=='full-module':
            if policy=='auto':full[n]=row['trees']['A']
            else:require(full[n]==row['trees']['A'],'full worker tree parity')
    require(len(full)==5,'full five workloads')
    return {'cells':30,'generation_processes':60,'all_valid_pairs':27,'full_workload_pairs':20,'filtered_pairs':5,
            'valid_control_pairs':2,'intended_invalid_pairs':2,'unrelated_directory_pairs':1,'all_valid_tree_parity':True,
            'serial_parallel_same_first_error':True,'actual_retention_observation':True,'actual_performance_measured':False,
            'candidate_adopted':False,'actual_handoff_implemented':False}
def summarize_scopes(rows,inputrows):
    scopes=[]
    for row in rows:
        n,scope,policy=row['cell']
        if scope=='control':continue
        t=row['observer']['totals'];h=row['observer']['header']
        scopes.append({'workload':n,'scope':scope,'policy':policy,'actual_jobs':h['jobs'],'input_wasm_bytes':inputrows[n,scope]['input_wasm_bytes'],
            'actual_rust_bytes':row['trees']['A']['rust_bytes'],'totals':t,'batch_digest':row['observer']['batch_digest']})
    return scopes
def one_cell(runner,cell,scratch,out,inputs,inputrows,identity,bins,env):
    n,scope,policy=cell;name=key(cell);work=scratch/name;work.mkdir();private=work/'observer';private.mkdir()
    actual=inputs/((('valid' if n=='unrelated' else n)+'.wasm'))
    args=[] if scope=='control' else inputrows[n,scope]['compile_args']
    args=[*args,*([] if policy=='auto' else ['--jobs',policy])]
    expected=1 if n in ('invalid','unrelated') else 0
    trees={};statuses={};logs={};guard_clear=True;before=None;raw_error=[]
    for arm in ('A','B'):
        branch=work/arm;branch.mkdir();project=branch/'project'
        if expected:
            project.mkdir();(project/'unchanged-sentinel.txt').write_bytes(b'unchanged prior output\n')
            if n=='invalid':(project/'.igata-generated').write_bytes(b'1\n')
            initial=tree(project)
            if before is None:before=initial
            else:require(initial==before,'identical pre-existing output tree')
        extra={**env}
        if arm=='B':extra['IGATA_RETENTION_CENSUS_DIR']=str(private)
        else:extra.pop('IGATA_RETENTION_CENSUS_DIR',None)
        receipt,raw=runner.run(name+'-'+arm,[bins[arm],'compile',actual,'-o',project,*args],env=extra,timeout=120,expected_exit=expected)
        trees[arm]=tree(project);statuses[arm]=receipt['exit'];logs[arm]=receipt['raw_log_sha256'];guard_clear &= receipt['guard'] is None
        if expected:raw_error.append(raw.read_bytes())
    row={'cell':list(cell),'compiler_sha256':identity,'trees':trees,'exit':statuses,'raw_log_sha256':logs,'guard_clear':guard_clear}
    require(trees['A']==trees['B'] and guard_clear and statuses=={'A':expected,'B':expected},'pair parity/resource/status')
    if expected:
        require(trees['A']==before and raw_error[0]==raw_error[1],'failure preserves prior tree and exact same raw error')
        if n=='invalid':
            require(re.fullmatch(rb'igata: type mismatch: expected i32, found i64(?: \(at offset 0x[0-9a-f]+\))?\n',raw_error[0]) is not None,'exact first intended core type error')
            row['error_observer']=invalid_records(private,policy)
        else:
            require(raw_error[0]==b'igata: refusing to overwrite an unrelated directory\n' and not list(private.iterdir()),'exact distinct markerless directory rejection')
            row['observer_absent']=True
        row.update(before=before,intended_error=True)
    else:
        def sample():require(runner.allowed(runner.observe()) and time.monotonic()<runner.deadline,'private numeric checkpoint resource/deadline')
        summary,batches=valid_records(private,policy,sample);row['observer']=summary
        batchfile=out/(name+'-batch-summary.json');batchfile.write_bytes(canonical(batches)+b'\n')
        require(digest(batches)==summary['batch_digest'],'canonical batch digest')
        row['batch_file_sha256']=sha(batchfile)
        if n=='valid':
            t=summary['totals']
            require(t['bodies']==2 and t['batches']==1 and (t['serial_batches']==1 if policy=='1' else t['parallel_batches']==1),'actual valid control scheduling')
    put(out/(name+'-cell.json'),row);shutil.rmtree(work)
    require(runner.allowed(runner.observe()) and time.monotonic()<runner.deadline,'post-cell resource/deadline')
    return row
def failure_fields(exc,stage):
    allowed={'run.py','retention_gate.py','guard.py'}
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
    require(not scratch.exists() and not out.exists(),'fresh isolated scope');scratch.mkdir();out.mkdir()
    runner=Runner(scratch,out,[base,materials,scratch,out,os.environ.get('RUNNER_TEMP'),os.environ.get('GITHUB_WORKSPACE')])
    stage='setup';failed=False;rows=[]
    try:
        require(runner.allowed(runner.start),'initial guard incl OOM')
        pins=read(materials/'source-pins.json');manifest=read(materials/'materials-sha256.json')
        require(set(manifest)==MATERIALS and all(sha(materials/x)==h for x,h in manifest.items()),'exact material identity')
        require(git(base,'rev-parse','HEAD')==pins['remote_baseline'] and git(base,'rev-parse','HEAD^{tree}')==pins['baseline_tree'] and not git(base,'status','--porcelain'),'immutable baseline')
        require(all(sha(base/x)==h for x,h in {**pins['baseline_source'],**pins['unchanged_source']}.items()),'baseline source pins')
        patch=scratch/'observer.patch';patch.write_bytes(base64.b64decode((materials/'observer.patch.b64').read_text().strip(),validate=True));require(sha(patch)==pins['patch_sha256'],'decoded observer patch')
        stage='observer-source';cand=scratch/'candidate-source'
        runner.run('observer-worktree',['git','-C',base,'worktree','add','--detach',cand,pins['remote_baseline']],timeout=60)
        rev=apply_and_commit(runner,cand,'observer',patch,pins['candidate_tree'],pins['remote_baseline'],pins['normal_delta'])
        require(all(sha(cand/x)==h for x,h in {**pins['candidate_source'],**pins['unchanged_source']}.items()),'candidate exact source')
        require(sha(materials/'input-pins.jsonl')==pins['input_pins_sha256'] and sha(materials/'controls.json')==pins['controls_sha256'],'exact input pins')
        inputrows={(x['workload'],x['scope']):x for x in (json.loads(line) for line in (materials/'input-pins.jsonl').read_text().splitlines())}
        require(set(inputrows)=={(n,s) for n in NAMES for s in ('full-module','entry-filtered')},'exact workload inventory')
        stage='pinned-toolchain';env,flags=tools(runner,scratch,out,pins);inputs=scratch/'inputs';inputs.mkdir()
        controls=read(materials/'controls.json');require(set(controls)=={'valid','invalid'},'exact two fixed synthetic Wasm controls')
        for n,f in controls.items():
            target=inputs/(n+'.wasm');target.write_bytes(base64.b64decode(f['base64'],validate=True))
            require(sha(target)==f['sha256'] and target.stat().st_size==f['bytes'],'control binary identity')
        for n in NAMES:
            f=pins['fixtures'][n];dest=inputs/(n+'.wasm')
            acquire(runner,'fetch-'+n,'https://raw.githubusercontent.com/'+f['path'],dest,f['sha256'])
            require(dest.stat().st_size==f['bytes'],'fixture size')
            for scope in ('full-module','entry-filtered'):
                require(inputrows[n,scope]['input_wasm_sha256']==f['sha256'] and inputrows[n,scope]['input_wasm_bytes']==f['bytes'],'input duplicate pins')
        runner.run('cargo-fetch',['cargo','fetch','--locked','--target','x86_64-unknown-linux-gnu'],cwd=base,env=env,timeout=180)
        stage='compiler-build'
        A,_,aa=runner.build('reference',base,scratch/'target-reference',pins['remote_baseline'],pins['baseline_tree'],env,flags)
        B,_,bb=runner.build('observer',cand,scratch/'target-observer',rev,pins['candidate_tree'],env,flags)
        identity={'A':sha(A),'B':sha(B)};require(len(set(identity.values()))==2,'distinct actual compiler binaries')
        put(out/'identity.json',{'compiler_sha256':identity,'reference':aa,'observer':bb,'candidate_adopted':False})
        compact('IGATA_RETENTION_CENSUS_COMPILERS ',{'compiler_sha256':identity,'trees':[pins['baseline_tree'],pins['candidate_tree']],'identity_sha256':sha(out/'identity.json'),'oom_counters':{k:runner.start[k] for k in OOM_KEYS}})
        for cell in cells():
            stage=key(cell)
            row=one_cell(runner,cell,scratch,out,inputs,inputrows,identity,{'A':A,'B':B},env);rows.append(row)
            if cell[1]=='full-module' and cell[2]!='auto':
                auto=next(x for x in rows if x['cell']==[cell[0],cell[1],'auto']);require(row['trees']==auto['trees'],'full worker output exactly equal')
            if cell==('valid','control','4'):
                serial=next(x for x in rows if x['cell']==['valid','control','1']);require(row['trees']==serial['trees'],'valid control output parity')
            if cell==('invalid','control','4'):
                serial=next(x for x in rows if x['cell']==['invalid','control','1']);require(row['raw_log_sha256']==serial['raw_log_sha256'],'serial/parallel exact first error')
            compact('IGATA_RETENTION_CENSUS_CELL ',{k:row[k] for k in ('cell','exit','guard_clear','compiler_sha256','trees','observer','error_observer','intended_error','observer_absent') if k in row})
        stage='complete-cells';summary=verify_cells(rows,identity)
        require(not git(base,'status','--porcelain') and not git(cand,'status','--porcelain') and identity=={'A':sha(A),'B':sha(B)},'final exact source/compiler identity')
        scopes=summarize_scopes(rows,inputrows);final_obs=runner.observe();require(runner.allowed(final_obs) and oom_unchanged(runner.start,final_obs),'final OOM/resource gate')
        summary.update(oom_counter_guard=True,oom_counters={k:final_obs[k] for k in OOM_KEYS},compiler_sha256=identity,scopes=scopes,identity_sha256=sha(out/'identity.json'),cells_sha256=digest(rows))
        put(out/'completion.json',summary)
    except Exception as exc:
        failed=True;record=failure_fields(exc,stage)
        if runner.steps:record['last_step']={k:runner.steps[-1].get(k) for k in ('name','exit','raw_log_sha256')};record['guard']=bool(runner.steps[-1].get('guard'))
        put(out/'first-failure.json',record);compact('IGATA_RETENTION_CENSUS_FAILURE ',record)
    put(out/'resource-summary.json',{'initial':runner.start,'final':runner.observe(),'steps':runner.steps,'failure':failed,'candidate_adopted':False})
    files={f.relative_to(out).as_posix():sha(f) for f in sorted(out.rglob('*')) if f.is_file()}
    size=sum(f.stat().st_size for f in out.rglob('*') if f.is_file())
    put(out/'artifact-manifest.json',{'files':files,'bytes_before_manifest':size,'candidate_adopted':False})
    require(size+(out/'artifact-manifest.json').stat().st_size<=MAX_ARTIFACT and runner.allowed(runner.observe()) and not failed,'bounded complete artifact gate')
    compact('IGATA_RETENTION_CENSUS_VERIFIED ',{**{k:v for k,v in summary.items() if k!='scopes'},'completion_sha256':sha(out/'completion.json'),'workload_scope_count':len(summary['scopes'])})
if __name__=='__main__':main()
