#!/usr/bin/env python3
"""Predeclared paired diagnostic-only sample; never an official benchmark."""
import argparse, hashlib, json, os, random, shutil, statistics, subprocess, tempfile
from pathlib import Path

SEED=20270108
ROUNDS=8
SCOPES={'full-module':[], 'entry-filtered':['--entry','_llvm_bswap_i32','--entry','_memcpy','--entry','_memset']}
POLICIES=('baseline','reserve')
PIN='9234df235b3a8dd74a28a3c0443dd18128037bed13e01bb6667736cb8e74ebf8'
BASE='08c36c89b8581e512c31e3142783d6742d5209df3557cdcfe8350fcb6df282ab'
BASE_TREE='8608c2a5ee10ffe8a6a306305e19135ee79888d29564337a01b4442024aa809e'
NORMAL_TREE='41c3c68c0b94c63c7e0189f20f893f0b20eda578e59654241eb6d6563bf1bc25'
PROBE_TREE='201273afd2b9813c99b5e1e050fcf809bcd65407fafcef1909e0492773c7387f'
LOCK_SHA='43b2860804ca3b0273ff1d2bce1214744e194b2d0cb4e7a5d15dd6795c979737'
FIXED=('emit_start','after_input_read','after_input_decode','after_module_parse','after_private_validation','after_metadata','schedule','before_plan','after_plan','before_lower_all','after_lower_all','before_commit','after_commit')
RSS=('vm_rss_kib','vm_hwm_kib','rss_anon_kib','rss_file_kib','threads')
APPEND=('calls','header_len','header_capacity','code_len','code_capacity','final_len','final_capacity','max_final_slack')
DISPATCH_BYTES=len('loop{match pc{')+len('_=>return Err(Trap::Unreachable)}}}\n')

def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def put(p,obj):
    with p.open('x') as f:print(json.dumps(obj,indent=2,sort_keys=True),file=f)
def line(f,obj):print(json.dumps(obj,sort_keys=True),file=f,flush=True)
def git(source,*args):return subprocess.check_output(['git','-C',source,*args],text=True).strip()
def dist(xs):return {'min':min(xs),'median':statistics.median(xs),'max':max(xs),'samples':xs}
def free(tmp):
    n=shutil.disk_usage(tmp).free
    if n<=42*1024**3//10:raise RuntimeError(f'output filesystem safety guard: {n}')
def tree(root):
    result=[];h=hashlib.sha256();size=0
    for p in sorted(root.rglob('*')):
        if p.is_symlink():raise RuntimeError('unexpected symlink')
        if p.is_file():
            name=p.relative_to(root).as_posix();digest=sha(p);n=p.stat().st_size;size+=n
            h.update(name.encode()+b'\0'+digest.encode()+b'\n');result.append((name,digest,n))
        elif not p.is_dir():raise RuntimeError('unexpected file type')
    assert result
    return {'sha256':h.hexdigest(),'files':len(result),'bytes':size,'entries':result}
def compact(r):return {k:v for k,v in r.items() if k!='entries'}

def summarize(events,run,elapsed,peak,smaps=False):
    fixed={phase:[e for e in events if e['phase']==phase and e['batch'] is None] for phase in FIXED}
    assert all(len(e)==1 for e in fixed.values())
    fixed={phase:e[0] for phase,e in fixed.items()}
    assert [e['phase'] for e in events if e['batch'] is None]==list(FIXED)
    assert all(e['policy']==run['policy'] for e in events)
    assert all(a['elapsed_ns']<=b['elapsed_ns'] for a,b in zip(events,events[1:]))
    for e in events:
        assert all(isinstance(e.get(k),int) and e[k]>=0 for k in RSS)
        assert all(isinstance(e['append'].get(k),int) and e['append'][k]>=0 for k in APPEND)
    for a,b in zip(events,events[1:]):assert all(a['append'][k]<=b['append'][k] for k in APPEND)
    # Keep sampled HWM decreases independently of wait4.
    decreases=[{'previous_event':i,'from_phase':a['phase'],'from_kib':a['vm_hwm_kib'],
                'next_event':i+1,'to_phase':b['phase'],'to_kib':b['vm_hwm_kib']}
               for i,(a,b) in enumerate(zip(events,events[1:])) if a['vm_hwm_kib']>b['vm_hwm_kib']]
    schedule=fixed['schedule']['extra']
    assert schedule['requested_jobs']==0 and schedule['body_count']==755 and schedule['encoded_body_bytes']==496713 and 1<=schedule['jobs']<=64
    batch_count=fixed['after_lower_all']['extra']['batch_count'];batch_rows=[]
    for i in range(batch_count):
        group=[e for e in events if e['batch']==i];assert [e['phase'] for e in group]==['before_lower_batch','after_lower_batch','after_emit_batch']
        before,lower,after=group;count=lower['extra']['result_count'];assert before['extra']['remaining']-after['extra']['remaining']==count
        assert lower['extra']['retained_code_len']<=lower['extra']['retained_code_capacity']
        batch_rows.append({'batch':i,'count':count,'retained_len':lower['extra']['retained_code_len'],'retained_capacity':lower['extra']['retained_code_capacity'],
                           'lower_ns':lower['elapsed_ns']-before['elapsed_ns'],'emit_ns':after['elapsed_ns']-lower['elapsed_ns']})
    assert sum(b['count'] for b in batch_rows)==755
    assert fixed['before_lower_all']['extra']['body_count']==755
    append=fixed['after_lower_all']['append'];assert append['calls']>0
    assert append['final_len']==append['header_len']+append['code_len']+append['calls']*DISPATCH_BYTES
    assert append['final_capacity']>=append['final_len'] and append['code_capacity']>=append['code_len'] and append['header_capacity']>=append['header_len']
    assert append==fixed['after_commit']['append']
    observations={e['phase']:e.get('mapping_rss_observation') for e in events if e.get('mapping_rss_observation') is not None}
    assert set(observations)==({'after_input_read','before_lower_all','after_lower_all','after_commit'} if smaps else set())
    for obs in observations.values():
        assert obs['available'] and obs['self_executable_mapping_count']>0 and obs['sample_elapsed_ns']>0
        assert obs['total_mapping_rss_kib']==sum(obs[k] for k in ('self_executable_mapping_rss_kib','other_inode_mapping_rss_kib','inode_zero_mapping_rss_kib'))
    phase_metrics={phase:{k:e[k] for k in (*RSS,'elapsed_ns')} for phase,e in fixed.items()}
    durations={b+'-minus-'+a:fixed[b]['elapsed_ns']-fixed[a]['elapsed_ns'] for a,b in zip(FIXED,FIXED[1:])}
    assert elapsed>0 and peak>0
    return {**run,'schedule':schedule,'append':append,'batches':batch_rows,'batch_count':batch_count,
       'retained_code_capacity_peak':max(x['retained_capacity'] for x in batch_rows), 'retained_code_len_peak':max(x['retained_len'] for x in batch_rows),
       'peak_sampled_rss_kib':max(e['vm_rss_kib'] for e in events),'peak_sampled_hwm_kib':max(e['vm_hwm_kib'] for e in events),
       'max_rss_anon_kib':max(e['rss_anon_kib'] for e in events),'max_rss_file_kib':max(e['rss_file_kib'] for e in events),
       'diagnostic_wait4_peak_kib':peak,'diagnostic_wait4_elapsed_ns':elapsed,'sampled_hwm_decreases':decreases,
       'phase_metrics':phase_metrics,'approximate_phase_durations_ns':durations,'separate_mapping_observations':observations}

def main():
    p=argparse.ArgumentParser()
    for k in ('source','baseline','probe','baseline-receipt','probe-receipt','identity','lua','out','tmp'):p.add_argument('--'+k,type=Path,required=True)
    p.add_argument('--smaps',action='store_true');a=p.parse_args();rounds=1 if a.smaps else ROUNDS;seed=20270111 if a.smaps else SEED;source=a.source.resolve();base=a.baseline.resolve();probe=a.probe.resolve();lua=a.lua.resolve();out=a.out.resolve();tmp=a.tmp.resolve()
    identity=json.loads(a.identity.read_text())
    assert identity['baseline_commit']==BASE and identity['baseline_tree']==BASE_TREE
    NORMAL=identity['normal_commit'];PROBE=identity['probe_commit'];REFERENCE=identity['reference_sha256']
    assert identity['normal_tree']==NORMAL_TREE and identity['probe_tree']==PROBE_TREE
    assert git(source,'rev-parse',NORMAL+'^{tree}')==NORMAL_TREE
    assert git(source,'rev-parse',NORMAL+'^')==BASE and git(source,'rev-parse',PROBE+'^')==NORMAL
    assert sha(base)==REFERENCE and sha(lua)==PIN and lua.stat().st_size==520025 and sha(probe)!=REFERENCE
    assert git(source,'rev-parse','HEAD')==PROBE and git(source,'rev-parse','HEAD^{tree}')==PROBE_TREE and not git(source,'status','--porcelain')
    assert git(source,'rev-parse',BASE+'^{tree}')==BASE_TREE
    assert git(source,'diff','--name-only',BASE,NORMAL).splitlines()==['src/lower.rs']
    assert set(git(source,'diff','--name-only',NORMAL,PROBE).splitlines())=={'src/lib.rs','src/lower.rs','src/reservation_probe.rs'}
    b=json.loads(a.baseline_receipt.read_text());d=json.loads(a.probe_receipt.read_text())
    assert b['binary_sha256']==sha(base) and d['binary_sha256']==sha(probe) and d['commit']==PROBE and d['tree']==PROBE_TREE
    assert all(r['actual_root_compiled'] and r['exit']==0 for r in (b,d)) and b['flags']==d['flags']
    assert b['commit']==BASE and b['tree']==BASE_TREE and b['source_lock_sha256']==d['source_lock_sha256']==LOCK_SHA
    assert identity['probe_sha256']==sha(probe) and identity['same_runner_reference_and_probe_builds']
    identity=['src','Cargo.toml','Cargo.lock','.cargo','LICENSE','recipes/sqlite-memory','recipes/lua','recipes/zlib','scripts/workloads.sh','scripts/workloads/generation-time.c','scripts/workloads/check-generation.cjs','scripts/workloads/generation-pair.sh']
    subprocess.run(['git','-C',source,'diff','--quiet',b['commit'],BASE,'--',*identity],check=True)
    out.mkdir(exist_ok=False);rng=random.Random(seed);orders={}
    for scope in SCOPES:
        arms=[bool(rng.getrandbits(1))] if a.smaps else [False]*4+[True]*4;rng.shuffle(arms);orders[scope]=arms
    schedule=[]
    for i in range(1,rounds+1):
        scopes=list(SCOPES);rng.shuffle(scopes)
        for scope in scopes:
            arms=list(POLICIES)
            if orders[scope][i-1]:arms.reverse()
            schedule.extend({'round':i,'scope':scope,'policy':arm,'order':arms} for arm in arms)
    put(out/'schedule.json',schedule);put(out/'metadata.json',{'kind':'diagnostic only; not official benchmark',
        'seed':seed,'rounds':rounds,'separate_smaps_observation':a.smaps,'affinity_cpu_count':len(os.sched_getaffinity(0)),'normal_candidate_commit':NORMAL,'probe_source_commit':PROBE,'probe_source_tree':PROBE_TREE,
        'comparison_base_commit':BASE,'comparison_base_tree':BASE_TREE,'reference_build_commit':b['commit'],'reference_build_tree':b['tree'],'hosted_same_runner_reference_build':True,'runner_identity_sha256':sha(a.identity),
        'reference_identity_paths':identity,'reference_identity_diff_exit':0,'reference_sha256':sha(base),'probe_sha256':sha(probe),
        'reference_receipt_sha256':sha(a.baseline_receipt),'probe_receipt_sha256':sha(a.probe_receipt),'build_flags':b['flags'],'input_sha256':PIN,'input_bytes':520025,
        'output_scopes':SCOPES,'timer_sha256':sha(source/'scripts/workloads/generation-time.c'),'worker_batch_policy':'old production unchanged',
        'limitations':'sampled procfs approximate; all decreases retained; capacity aggregates do not attribute allocator/RSS causation; logging overhead; wait4 process peak separate; no adoption from diagnostic'})
    env=dict(os.environ);env.pop('IGATA_RESERVATION_PROBE',None);env.pop('IGATA_RESERVATION_SMAPS',None);refs={}
    with (out/'reference-trees.jsonl').open('x') as f:
        for scope,args in SCOPES.items():
            free(tmp)
            with tempfile.TemporaryDirectory(prefix='igata-reserve-reference-',dir=tmp) as t:
                root=Path(t)/'guest';subprocess.run([base,'compile',lua,'-o',root,*args],env=env,check=True);refs[scope]=tree(root)
            line(f,{'scope':scope,**compact(refs[scope])})
    results=[]
    with tempfile.TemporaryDirectory(prefix='igata-reserve-timer-',dir=tmp) as t,(out/'events.jsonl').open('x') as ev,(out/'runs.jsonl').open('x') as runs:
        timer=Path(t)/'generation-time';subprocess.run(['cc','-std=c11','-O2',source/'scripts/workloads/generation-time.c','-o',timer],check=True)
        for run in schedule:
            scope=run['scope'];policy=run['policy'];free(tmp)
            with tempfile.TemporaryDirectory(prefix='igata-reserve-phase-',dir=tmp) as r:
                root=Path(r)/'guest';child=subprocess.run([timer,probe,'compile',lua,'-o',root,*SCOPES[scope]],env={**env,'IGATA_RESERVATION_PROBE':policy,**({'IGATA_RESERVATION_SMAPS':'1'} if a.smaps else {})},capture_output=True)
                events=[]
                for raw in child.stderr.decode(errors='replace').splitlines():
                    if not raw.startswith('IGATA_RESERVATION '):
                        line(ev,{**run,'unparsed_stderr':raw});continue
                    event=json.loads(raw.removeprefix('IGATA_RESERVATION '));events.append(event);line(ev,{**run,**event})
                if child.returncode!=0:
                    put(out/'failure.json',{**run,'exit':child.returncode,'stderr':child.stderr.decode(errors='replace')});raise RuntimeError('diagnostic failed')
                receipt=tree(root);elapsed,peak=map(int,child.stdout.split());result=summarize(events,run,elapsed,peak,a.smaps)
                result['tree']=compact(receipt);result['equal_reference_tree']=receipt==refs[scope];result['event_count']=len(events);line(runs,result);results.append(result)
                if receipt!=refs[scope]:raise RuntimeError('output tree diverged')
    assert len(results)==4*rounds and all(r['equal_reference_tree'] for r in results)
    expected_schedule=results[0]['schedule'];assert all(r['schedule']==expected_schedule for r in results)
    pairs=[];summary=[]
    for scope in SCOPES:
        for i in range(1,rounds+1):
            rows={r['policy']:r for r in results if r['scope']==scope and r['round']==i};assert set(rows)==set(POLICIES)
            base_row,reserve_row=(rows[x] for x in POLICIES)
            assert [x['count'] for x in base_row['batches']]==[x['count'] for x in reserve_row['batches']]
            assert all(base_row['append'][k]==reserve_row['append'][k] for k in ('calls','header_len','code_len','final_len'))
            assert base_row['retained_code_len_peak']==reserve_row['retained_code_len_peak']
            pairs.append({'scope':scope,'round':i,'append_capacity_saved_bytes':base_row['append']['final_capacity']-reserve_row['append']['final_capacity'],
                'retained_peak_capacity_saved_bytes':base_row['retained_code_capacity_peak']-reserve_row['retained_code_capacity_peak'],
                'rss_ratio':reserve_row['diagnostic_wait4_peak_kib']/base_row['diagnostic_wait4_peak_kib'],'time_ratio':reserve_row['diagnostic_wait4_elapsed_ns']/base_row['diagnostic_wait4_elapsed_ns']})
        for policy in POLICIES:
            rows=[r for r in results if r['scope']==scope and r['policy']==policy];assert len(rows)==rounds
            summary.append({'scope':scope,'policy':policy,
              'append':{k:dist([r['append'][k] for r in rows]) for k in APPEND},
              'phase_metrics':{phase:{k:dist([r['phase_metrics'][phase][k] for r in rows]) for k in RSS} for phase in FIXED},
              'approximate_phase_durations_ns':{k:dist([r['approximate_phase_durations_ns'][k] for r in rows]) for k in rows[0]['approximate_phase_durations_ns']},
              **{k:dist([r[k] for r in rows]) for k in ('retained_code_capacity_peak','retained_code_len_peak','diagnostic_wait4_peak_kib','diagnostic_wait4_elapsed_ns','max_rss_anon_kib','max_rss_file_kib')},
              'sampled_hwm_decrease_count':sum(len(r['sampled_hwm_decreases']) for r in rows)})
    assert len(pairs)==2*rounds
    put(out/'pairs.json',pairs);put(out/'summary.json',summary);put(out/'completion.json',{'runs':len(results),'pairs':len(pairs),'reference_trees':len(refs),'raw_events':sum(r['event_count'] for r in results),'all_tree_matches':True,'all_append_used_bytes_matches':True,'official_performance':False,'separate_smaps_observation':a.smaps,'sample_exclusions':0})
    print(f'{len(results)} diagnostic runs, {len(pairs)} adjacent pairs, two reference trees; separate smaps={a.smaps}, no exclusions')

def compact_failure_record(exc):
    """Failure-only observability: never change, skip, or retry a check."""
    import traceback
    frames=traceback.extract_tb(exc.__traceback__)
    here=[f for f in frames if Path(f.filename).name==Path(__file__).name]
    last=here[-1] if here else frames[-1]
    result={'exception_type':type(exc).__name__,'file':Path(last.filename).name,
            'line':last.lineno,'check':(last.line or '')[:512] if here else None}
    context={};tb=exc.__traceback__;found=None
    while tb is not None:
        if Path(tb.tb_frame.f_code.co_filename).name==Path(__file__).name:found=tb.tb_frame.f_locals
        tb=tb.tb_next
    if found is not None:
        run=found.get('run')
        if isinstance(run,dict):
            context['run']={k:run[k] for k in ('scope','policy','round') if k in run and isinstance(run[k],(str,int))}
        def nums(value,keys):
            return {k:value[k] for k in keys if isinstance(value,dict) and k in value and isinstance(value[k],(int,bool,type(None)))}
        app=found.get('append');sched=found.get('schedule');expected=found.get('expected_schedule')
        keys=('jobs','requested_jobs','body_count','encoded_body_bytes')
        if isinstance(app,dict):context['append']=nums(app,APPEND)
        if isinstance(sched,dict):context['schedule']=nums(sched,keys)
        if isinstance(expected,dict):context['expected_schedule']=nums(expected,keys)
        events=found.get('events')
        if isinstance(events,list):
            phases=(*FIXED,'before_lower_batch','after_lower_batch','after_emit_batch')
            context['event_count']=len(events)
            context['phase_counts']={p:sum(1 for e in events if isinstance(e,dict) and e.get('phase')==p) for p in phases}
            if events and isinstance(events[-1],dict):
                e=events[-1];last_event=nums(e,('batch','elapsed_ns',*RSS));last_event['phase']=e.get('phase') if e.get('phase') in phases else 'unknown'
                last_event['append']=nums(e.get('append'),APPEND)
                last_event['extra']=nums(e.get('extra'),('jobs','requested_jobs','body_count','encoded_body_bytes','remaining','result_count','retained_code_len','retained_code_capacity','batch_count'))
                mapping=e.get('mapping_rss_observation')
                last_event['mapping']=nums(mapping,('available','self_executable_mapping_count','self_executable_mapping_rss_kib','other_inode_mapping_rss_kib','inode_zero_mapping_rss_kib','total_mapping_rss_kib','sample_elapsed_ns'))
                context['last_event']=last_event
        for k in ('receipt','identity','b','d','result'):
            value=found.get(k)
            if isinstance(value,dict):
                hashes={n:value[n] for n in ('sha256','tree','commit','binary_sha256','source_lock_sha256','normal_tree','probe_tree','reference_sha256','probe_sha256') if isinstance(value.get(n),str) and len(value[n])==64 and all(c in '0123456789abcdef' for c in value[n])}
                allowed=nums(value,('files','bytes','actual_root_compiled','exit','equal_reference_tree','candidate_adopted','official_performance'))
                if hashes or allowed:context[k]={**hashes,**allowed}
    result['context']=context
    data=json.dumps(result,sort_keys=True,separators=(',',':'))
    if len(data.encode())>3500:
        result['context']={k:context[k] for k in ('run','event_count','phase_counts','append','schedule') if k in context}
        result['context_truncated']=True;data=json.dumps(result,sort_keys=True,separators=(',',':'))
    if len(data.encode())>3500:
        result.pop('context',None);result['context_truncated']=True;data=json.dumps(result,sort_keys=True,separators=(',',':'))
    return data

if __name__=='__main__':
    import sys
    try:
        main()
    except Exception as exc:
        try:message=compact_failure_record(exc)
        except Exception:message=json.dumps({'exception_type':type(exc).__name__,'compact_record_unavailable':True})
        print('IGATA_DIAGNOSTIC_FAILURE '+message,file=sys.stderr,flush=True)
        raise
