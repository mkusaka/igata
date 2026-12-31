"""Strict numeric/identity/coverage postprocessor; never runs a compiler or benchmark."""
import base64,hashlib,json,math,random,re,statistics
from pathlib import Path
from guard import sha
NAMES=('mpy','qjs','graphviz','sqlite3','lua')
SCOPES=('full-module','entry-filtered')
KINDS=('A/A','A/B')
SEEDS=(20270108,20270109)
CASES={'legacy':('mix','ring','calls'),'helper-heavy':('add_chain',)}
N=50000
SAMPLES=101
TOTAL=104
COST={'mix':13,'ring':23,'calls':15,'add_chain':11}
def read(p):return json.loads(p.read_text())
def readlines(p):return [json.loads(x) for x in p.read_text().splitlines()]
def digest_ok(x):return isinstance(x,str) and re.fullmatch('[0-9a-f]{64}',x) is not None
def num(x):return type(x) is int and x>0
def norm_ok(x,hit=False):
    assert x['normalized_flat_sha256']==x['reference_flat_sha256'] and digest_ok(x['normalized_flat_sha256'])
    assert x['other_files_exact'] is True and x['runtime_exact_after_helper_removal'] is True
    assert type(x['expanded_helper_calls']) is int and x['expanded_helper_calls']>=0 and (not hit or x['expanded_helper_calls']>0)
    assert num(x['reference_rust_bytes']) and num(x['candidate_rust_bytes'])
def close(a,b):return math.isclose(a,b,rel_tol=1e-9,abs_tol=1e-9)
def fixed_schedule(seed):
    rng=random.Random(seed);orientation={}
    for kind in KINDS:
        for n in NAMES:
            for scope in SCOPES:
                v=[False]*4+[True]*4;rng.shuffle(v);orientation[kind,n,scope]=v
    result=[]
    for r in range(1,9):
        blocks=[(k,n,s) for k in KINDS for n in NAMES for s in SCOPES];rng.shuffle(blocks)
        for k,n,s in blocks:
            arms=['A0','A1'] if k=='A/A' else ['A','B']
            if orientation[k,n,s][r-1]:arms.reverse()
            result.append({'round':r,'pair_kind':k,'workload':n,'scope':s,'order':arms})
    return result
def check_generation(out,seed,pins,identity):
    rows=readlines(out/'rows.jsonl');pairs=readlines(out/'pairs.jsonl');schedule=read(out/'schedule.json');warm=readlines(out/'warmup.jsonl');trees=readlines(out/'tree-receipts.jsonl')
    meta=read(out/'metadata.json');done=read(out/'completion.json')
    assert seed in SEEDS and meta['seed']==seed and meta['compiler_sha256']==identity
    assert meta['candidate_tree']=='fbedfd356fcd6b3c8da325a58c6e0d7cc2bc6a43889e43289119d11ec2b576d0'
    assert schedule==fixed_schedule(seed) and len(rows)==320 and len(pairs)==160 and len(warm)==20 and len(trees)==16
    assert {(x['binary'],x['workload'],x['scope']) for x in warm}=={(a,n,s) for a in ('A','B') for n in NAMES for s in SCOPES}
    assert all(x['exit']==0 and x['timed'] is False for x in warm)
    assert done['rows']==320 and done['pairs']==160 and done['warmups']==20 and done['strict_report_validator_sets']==32 and done['output_tree_checks']==16
    assert (out/'validator.txt').read_text().strip()=='32 strict ten-row reports validated'
    bytree={}
    for t in trees:
        k=(t['workload'],t['scope'],t['explicit_jobs']);assert k not in bytree;bytree[k]=t
        assert t['same_arm_repeat_tree_equal'] is True and t['same_arm_inplace_mtime_equal'] is True
        norm_ok(t['normalized'],t['scope']=='full-module')
        assert all(digest_ok(t[arm]['sha256']) and num(t[arm]['files']) and num(t[arm]['bytes']) for arm in ('A','B'))
        assert t['raw_rust_bytes']['A']==t['normalized']['reference_rust_bytes'] and t['raw_rust_bytes']['B']==t['normalized']['candidate_rust_bytes']
        assert t['raw_size_delta_bytes']==t['raw_rust_bytes']['B']-t['raw_rust_bytes']['A']
    assert set(bytree)=={(n,s,j) for n in NAMES for s in SCOPES for j in ((None,1,4,9) if n=='lua' else (None,))}
    for i,block in enumerate(schedule,1):
        lookup={};k=(block['workload'],block['scope']);pin=pins[k];t=bytree[(*k,None)]
        for j,arm in enumerate(block['order'],1):
            row=rows[(i-1)*2+j-1]
            assert all(row[x]==block[x] for x in ('round','pair_kind','workload','scope','order'))
            assert row['block_index']==i and row['member_index']==j and row['arm']==arm
            assert row['input_wasm_bytes']==pin['input_wasm_bytes'] and row['input_wasm_sha256']==pin['input_wasm_sha256'] and row['compile_args']==pin['compile_args']
            assert row['generated_rs_bytes']==t['raw_rust_bytes']['B' if arm=='B' else 'A']
            assert num(row['elapsed_ns']) and num(row['generate']['peak_kib']) and num(row['start_monotonic_ns'])
            assert close(row['generate']['ms'],round(row['elapsed_ns']/1e6,3))
            assert close(row['generate']['wasm_mb_per_s'],round(pin['input_wasm_bytes']*1000/row['elapsed_ns'],6))
            assert close(row['generate']['peak_rss_per_wasm_byte'],round(row['generate']['peak_kib']*1024/pin['input_wasm_bytes'],3))
            assert close(row['rust_bytes_per_wasm_byte'],round(row['generated_rs_bytes']/pin['input_wasm_bytes'],3))
            lookup[arm]=row
        assert rows[(i-1)*2]['start_monotonic_ns']<rows[(i-1)*2+1]['start_monotonic_ns']
        old,new=(lookup['A0'],lookup['A1']) if block['pair_kind']=='A/A' else (lookup['A'],lookup['B'])
        pair=pairs[i-1];assert pair['block_index']==i and all(pair[x]==block[x] for x in block)
        assert pair['raw_size_delta_bytes']==new['generated_rs_bytes']-old['generated_rs_bytes']
        assert close(pair['time_ratio'],new['elapsed_ns']/old['elapsed_ns']) and close(pair['rss_ratio'],new['generate']['peak_kib']/old['generate']['peak_kib'])
    cells=[]
    for name in NAMES:
        for scope in SCOPES:
            p=[x for x in pairs if x['workload']==name and x['scope']==scope]
            aa=[x['time_ratio'] for x in p if x['pair_kind']=='A/A'];ab=[x['time_ratio'] for x in p if x['pair_kind']=='A/B']
            b=[r for r in rows if r['workload']==name and r['scope']==scope and r['arm']=='B']
            assert len(aa)==len(ab)==len(b)==8
            speed=[x['input_wasm_bytes']*1000/x['elapsed_ns'] for x in b]
            rss=[x['generate']['peak_kib']*1024/x['input_wasm_bytes'] for x in b]
            size=[x['generated_rs_bytes']/x['input_wasm_bytes'] for x in b]
            med=lambda v:statistics.median(v)
            cells.append({'workload':name,'scope':scope,'A_A_median':med(aa),'A_A_range':[min(aa),max(aa)],'A_B_time_median':med(ab),'A_B_time_gate':med(ab)<=(1.10 if name=='lua' else 1.05),
              'full_initial':None if scope!='full-module' else med(speed)>=10 and med(rss)<=20 and med(size)<=30,
              'full_long':None if scope!='full-module' else med(speed)>=100 and med(rss)<=5 and med(size)<=10,
              'candidate_medians':[med(speed),med(rss),med(size)],'candidate_all_initial':all(s>=10 and r<=20 and z<=30 for s,r,z in zip(speed,rss,size)),
              'raw_source_delta_bytes':bytree[name,scope,None]['raw_size_delta_bytes']})
    return {'seed':seed,'rows':320,'pairs':160,'trees':16,'cells':cells,'initial_all_full_medians':all(x['full_initial'] for x in cells if x['scope']=='full-module'),'long_all_full_medians':all(x['full_long'] for x in cells if x['scope']=='full-module'),'time_gate_all':all(x['A_B_time_gate'] for x in cells),'raw':{x:sha(out/x) for x in ('rows.jsonl','pairs.jsonl','schedule.json','tree-receipts.jsonl','warmup.jsonl','metadata.json','validator.txt')}}
def check_ordinary(out,identity):
    e=read(out/'ordinary-receipt.json');assert e['actual'] is True and e['executables']=={'reference':identity['A'],'candidate':identity['B']}
    assert e['candidate_adopted'] is False and e['timed'] is False and e['new_width_mutant_executed'] is False and e['historical_width_mutant_scope_unchanged'] is True
    rows=e['ordinary_fixture_comparisons'];assert len(rows)==2
    for i,r in enumerate(rows):
        shard=(0,2)[i];assert r['actual_shape']['shards']==shard and r['cases_per_arm']==5328 and r['exact_fuel_trap_values']==6048
        trace=out/f'common-trace-{shard}.txt';assert r['actual_trace_sha256']==sha(trace)
        text=trace.read_text().splitlines();assert len(text)==2 and text[0]=='actual i32 helper cases: 5328' and text[1].startswith('exact ordered fuel and trap trace: ')
        values=json.loads(text[1].split(': ',1)[1]);assert len(values)==6048 and all(type(v) is int and v>=0 for v in values)
        assert all(set(r['actual_shape'][arm])=={'nested','alias','choice','typed_choice','trapping'} for arm in ('reference','candidate'))
        if shard==0:norm_ok(r['full_unsharded_normalization'],True)
    assert e['direct_positive_witness']['actual']==[1,0,4294967295] and e['direct_positive_witness']['exit']==0
    return {'actual_positive_common_cases_per_arm':10656,'exact_fuel_trap_values_per_arm':12096,'layouts':2,'new_width_mutant_executed':False,'receipt_sha256':sha(out/'ordinary-receipt.json')}
def metric(m):
    assert m['exit']==0 and num(m['elapsed_ns']) and num(m['peak_kib'])
    assert digest_ok(m['stdout_sha256']) and digest_ok(m['stderr_sha256'])
def runtime_schedule():
    result=[]
    for fixture in CASES:
        for seed in SEEDS:
            rng=random.Random(seed)
            orientation={k:rng.sample([False,False,True,True],4) for k in KINDS}
            for r in range(4):
                choices=['A/A','A/B'];rng.shuffle(choices)
                for k in choices:
                    arms=['A0','A1'] if k=='A/A' else ['A','B']
                    if orientation[k][r]:arms.reverse()
                    result.append((fixture,seed,r+1,k,arms))
    return result
def canonical_runtime_stdout(init,rows):
    lines=[f'init {init}']
    for x in rows:lines.append(f"{x['case']} {x['native_ns']} {x['guest_ns']} {x['result']} {x['fuel']}")
    return ('\n'.join(lines)+'\n').encode()
def row_sem(rows,fixture):
    assert len(rows)==len(CASES[fixture])*TOTAL
    result=[]
    for j,c in enumerate(CASES[fixture]):
        for i in range(TOTAL):
            r=rows[j*TOTAL+i]
            assert (r['case'],r['sample'],r['warmup'])==(c,i,i<3) and num(r['native_ns']) and num(r['guest_ns'])
            assert type(r['result']) is int and 0<=r['result']<2**32 and r['fuel']==4+N*COST[c]
            result.append((c,i,r['result'],r['fuel']))
    return result
def med_rows(rows,c):
    vals=[r['guest_ns'] for r in rows if r['case']==c and not r['warmup']];assert len(vals)==SAMPLES
    return statistics.median(vals)
def check_runtime(out,identity):
    done=read(out/'completion.json');assert done['actual'] and done['fixtures']==['legacy','helper-heavy'] and done['fresh_builds']==12 and done['runtime_pairs']==32 and done['external_series']==2 and done['startup_windows']==2
    assert done['candidate_adopted'] is False and done['p04_isolation_measured'] is False and done['compiler_sha256']==identity
    for n in ('structures','builds','runtime_pairs','external','startup'):
        file='runtime-pairs' if n=='runtime_pairs' else n
        assert done[n+'_sha256']==sha(out/(file+'.json'))
    structs=read(out/'structures.json');assert tuple(x['kind'] for x in structs)==('legacy','helper-heavy')
    for x in structs:
        norm_ok(x['normalized'],x['kind']=='helper-heavy')
        assert x['same_arm_regeneration_identity'] is True and all(digest_ok(x[k]) for k in ('input_wasm_sha256','driver_sha256','guest_lock_sha256','A_raw_tree_sha256','B_raw_tree_sha256'))
    assert structs[0]['input_wasm_sha256']=='0105bd71653cbbd8c057087f6beca37e05ce1cf0a0e47db07aa972e0f3a31cae'
    builds=read(out/'builds.json');assert len(builds)==12 and {(b['kind'],b['arm'],b['round']) for b in builds}=={(f,a,i) for f in CASES for a in ('A','B') for i in (1,2,3)}
    for b in builds:
        assert b['fresh_target'] is True and b['actual_root_compiled'] is True and digest_ok(b['section']['binary_sha256']) and num(b['section']['binary_bytes']) and digest_ok(b['section']['objdump_sha256'])
        assert b['source_lock_sha256']==next(x['guest_lock_sha256'] for x in structs if x['kind']==b['kind'])
        metric(b['fresh']);metric(b['unchanged'])
    pairs=read(out/'runtime-pairs.json');assert len(pairs)==32
    assert {(r['fixture'],r['seed'],r['round'],r['pair_kind']) for r in pairs}=={(f,s,i,k) for f in CASES for s in SEEDS for i in range(1,5) for k in KINDS}
    assert [(r['fixture'],r['seed'],r['round'],r['pair_kind'],r['order']) for r in pairs]==runtime_schedule()
    semantics={};ratios={}
    for pair in pairs:
        fixture=pair['fixture'];kind=pair['pair_kind'];mapping=pair['members']
        expected={'A0','A1'} if kind=='A/A' else {'A','B'}
        assert set(mapping)==set(pair['order'])==expected and len(pair['order'])==2 and pair['exact_semantic_trace_equal'] is True
        a,b=('A0','A1') if kind=='A/A' else ('A','B')
        for member in mapping.values():
            metric(member['measure']);assert num(member['init_ns']);v=row_sem(member['rows'],fixture)
            import hashlib
            assert hashlib.sha256(canonical_runtime_stdout(member['init_ns'],member['rows'])).hexdigest()==member['measure']['stdout_sha256']
            if fixture in semantics:assert semantics[fixture]==v
            else:semantics[fixture]=v
        for c in CASES[fixture]:
            value=med_rows(mapping[b]['rows'],c)/med_rows(mapping[a]['rows'],c)
            assert close(pair['p50_ratios'][c],value)
            ratios.setdefault((fixture,pair['seed'],kind,c),[]).append(value)
    for f in CASES:
        for s in SEEDS:
            for k in KINDS:
                same=[r for r in pairs if (r['fixture'],r['seed'],r['pair_kind'])==(f,s,k)]
                assert len(same)==4
                assert sum(r['order'][0]==('A0' if k=='A/A' else 'A') for r in same)==2
    # Exact independent external results and positive timers, same original legacy seed sequence.
    ext=read(out/'external.json');assert tuple(x['schedule_seed'] for x in ext)==SEEDS
    legacy=semantics['legacy'];external_metrics=[]
    for x in ext:
        assert x['input_sha256']==structs[0]['input_wasm_sha256'];metric(x['native_c_build'])
        r=x['records'];assert len(r)==len(legacy)
        for z,base in zip(r,legacy,strict=True):
            assert (z['case'],z['sample'],z['result'])==base[:3] and z['warmup']==(z['sample']<3)
            assert all(num(z[k]) for k in ('native_c_ns','v8_ns','wasmtime_ns'))
        for c in CASES['legacy']:
            p50=[]
            for pair in pairs:
                if pair['fixture']=='legacy' and pair['seed']==x['schedule_seed'] and pair['pair_kind']=='A/B':p50.append(med_rows(pair['members']['B']['rows'],c))
            native=statistics.median([z['native_c_ns'] for z in r if z['case']==c and not z['warmup']]);wasmtime=statistics.median([z['wasmtime_ns'] for z in r if z['case']==c and not z['warmup']])
            runtime=statistics.median(p50);external_metrics.append({'seed':x['schedule_seed'],'case':c,'candidate_over_native_c':runtime/native,'candidate_over_wasmtime':runtime/wasmtime,'P01_initial':runtime/native<=3,'P01_long':runtime/native<=1.5,'P02_initial':runtime/wasmtime<=1.5,'P02_long':runtime/wasmtime<=1})
    start=read(out/'startup.json');assert set(start)=={str(s) for s in SEEDS}
    startup=[]
    for s,arms in start.items():
        assert set(arms)=={'A','B'}
        for arm,rec in arms.items():
            assert set(rec)=={'fresh_inner_ns','fresh_process_ns','warm_inner_ns'}
            for kind_,seq in rec.items():
                assert len(seq)==101 and all(num(x) for x in seq)
                med=statistics.median(seq);startup.append({'seed':int(s),'arm':arm,'scope':kind_,'p50_ns':med,'p95_ns':sorted(seq)[(len(seq)*95-1)//100],'p99_ns':sorted(seq)[(len(seq)*99-1)//100],'initial':med<=1000000,'long':med<=100000})
    boundaries=read(out/'helper-boundaries.json');assert boundaries['equal'] is True and boundaries['raw_and_typed_checks_per_arm']==144 and len(boundaries['rows'])==72
    expected_bounds=[(a,n,f) for a in (0,1,0x80000000,2**32-1,2**32,2**64-1) for n in (1,2,17) for f in (0,4+11*n-1,4+11*n,4+11*n+1)]
    assert [tuple(x[:3]) for x in boundaries['rows']]==expected_bounds
    for a,n,f,tag,rem,expected in boundaries['rows']:
        assert n in (1,2,17);cost=4+11*n;s=a&0xffffffff
        for i in range(n,0,-1):s=(s+i)&0xffffffff;s=((s<<5)|(s>>27))&0xffffffff
        assert f in (0,cost-1,cost,cost+1) and tag==int(f>=cost) and expected==s and 0<=rem<=f and (f<cost or rem==f-cost)
    build_ratios=[]
    for fixture in CASES:
        values=[]
        for r in (1,2,3):
            aa=next(b for b in builds if (b['kind'],b['arm'],b['round'])==(fixture,'A',r))
            bb=next(b for b in builds if (b['kind'],b['arm'],b['round'])==(fixture,'B',r))
            values.append(bb['fresh']['elapsed_ns']/aa['fresh']['elapsed_ns'])
        build_ratios.append({'fixture':fixture,'ratios':values,'median':statistics.median(values),'gate':statistics.median(values)<=1.05})
    rt=[{'fixture':f,'seed':s,'kind':k,'case':c,'median':statistics.median(v),'range':[min(v),max(v)],'gate':None if k=='A/A' else statistics.median(v)<=1.05} for (f,s,k,c),v in sorted(ratios.items())]
    return {'actual':True,'fresh_build_pairs':6,'runtime_pairs':32,'build_ratios':build_ratios,'runtime_ratios':rt,'external_runtime':external_metrics,'startup':startup,'P04_isolation_measured':False,'all_build_gate':all(x['gate'] for x in build_ratios),'all_runtime_gate':all(x['gate'] for x in rt if x['kind']=='A/B'),'candidate_adopted':False}
def check_filtered(out,identity,pins):
    e=read(out/'completion.json');assert e['actual'] and e['compiler_sha256']==identity and not e['candidate_adopted']
    rows=e['rows'];assert tuple(x['workload'] for x in rows)==NAMES
    for x in rows:
        p=pins[x['workload'],'entry-filtered'];assert x['scope']=='entry-filtered' and x['input_sha256']==p['input_wasm_sha256'] and x['compile_args']==p['compile_args']
        norm_ok(x['normalized'])
        assert x['build_plus_test_not_pure_build'] and x['A']['lock_sha256']==x['B']['lock_sha256']
        for arm in ('A','B'):
            assert x[arm]['tests']==[1,0,0] and x[arm]['fresh_target'];metric(x[arm]['measure'])
            text=base64.b64decode(x[arm]['raw_test_stdout_b64'],validate=True)
            assert hashlib.sha256(text).hexdigest()==x[arm]['measure']['stdout_sha256'] and re.findall(r'test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored;',text.decode())==[('1','0','0')]
            assert x[arm]['raw_test_stderr_sha256']==x[arm]['measure']['stderr_sha256']
    return {'actual_filtered_workloads':5,'tests_per_arm':5,'build_plus_test_not_pure_build':True}
