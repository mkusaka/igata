#!/usr/bin/env python3
"""Verify completed experiment receipts and print a bounded numeric comparison."""
import hashlib,json,math,statistics,sys
from fractions import Fraction
from pathlib import Path
SEEDS=(20270112,20270113)
NAMES=('mpy','qjs','graphviz','sqlite3','lua')
SCOPES=('full-module','entry-filtered')
KINDS=('A/A','A/B')
PREFIX='IGATA_EARLY_DROP_EXPERIMENT_COMPLETE '
def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def read(p):return json.loads(p.read_text())
def lines(p):return [json.loads(s) for s in p.read_text().splitlines()]
def digest(x):
    assert isinstance(x,str) and len(x)==64 and all(c in '0123456789abcdef' for c in x)
    return x
def close(x,y):return math.isclose(x,float(y),rel_tol=1e-12,abs_tol=1e-12)
def disp(x):return round(float(x),6)
def dist(xs):return [disp(min(xs)),disp(statistics.median(xs)),disp(max(xs))]
def check_stat(d,xs):
    assert len(d['samples'])==len(xs) and all(close(a,b) for a,b in zip(d['samples'],xs))
    assert close(d['min'],min(xs)) and close(d['median'],statistics.median(xs)) and close(d['max'],max(xs))
def metric(r):
    assert all(type(r[k]) is int and r[k]>0 for k in ('input_wasm_bytes','elapsed_ns','generated_rs_bytes'))
    assert type(r['generate']['peak_kib']) is int and r['generate']['peak_kib']>0
    return (Fraction(r['input_wasm_bytes']*1000,r['elapsed_ns']), Fraction(r['generate']['peak_kib']*1024,r['input_wasm_bytes']), Fraction(r['generated_rs_bytes'],r['input_wasm_bytes']))
def evaluate_seed(root,pins,identity,expected,seed):
    d=root/str(seed);meta=read(d/'metadata.json');completion=read(d/'completion.json')
    assert meta['seed']==seed and meta['rounds']==8 and meta['no_sample_exclusions'] is True
    assert meta['comparison_base_commit']==identity['baseline_commit'] and meta['comparison_base_tree']==identity['baseline_tree']
    assert meta['candidate_commit']==identity['candidate_commit'] and meta['candidate_tree']==identity['candidate_tree']
    assert meta['compiler_sha256']=={'A':identity['baseline_sha256'],'B':identity['candidate_sha256']}
    assert meta['input_receipt_sha256']==identity['input_pins_sha256']
    assert meta['baseline_build_receipt_sha256']==sha(root/'reference-build.json') and meta['candidate_build_receipt_sha256']==sha(root/'candidate-build.json')
    assert meta['predeclared_candidate_gate']=={'initial_full_median_speed_mb_per_s_gte':10,'initial_full_median_peak_rss_wasm_ratio_lte':20,'initial_full_median_generated_rust_wasm_ratio_lte':30,'paired_median_time_ratio_lte_non_lua_both_scopes':1.05,'paired_median_time_ratio_lte_lua_both_scopes':1.10,'all_trials_reported':True,'independent_repeat_seeds':list(SEEDS),'long_term_speed_gte':100,'long_term_rss_lte':5,'long_term_size_lte':10}
    assert tuple(completion[k] for k in ('rows','pairs','warmups','strict_report_validator_sets','output_tree_checks'))==(320,160,20,32,40)
    rows=lines(d/'rows.jsonl');pairs=lines(d/'pairs.jsonl');schedule=read(d/'schedule.json');warm=lines(d/'warmup.jsonl');trees=lines(d/'tree-receipts.jsonl');stats=read(d/'summary.json')
    assert len(rows)==320 and len(pairs)==160 and len(schedule)==160 and len(warm)==20 and len(trees)==40 and len(stats)==10
    assert (d/'validator.txt').read_text().strip()=='32 strict ten-row reports validated'
    assert {(r['binary'],r['workload'],r['scope']) for r in warm}=={(b,n,s) for b in ('A','B') for n in NAMES for s in SCOPES} and all(r['exit']==0 and r['timed'] is False for r in warm)
    assert {(t['workload'],t['scope'],t['explicit_jobs']) for t in trees}=={(n,s,j) for n in NAMES for s in SCOPES for j in (None,1,4,9)}
    for t in trees:
        assert t['equal'] is True and t['A']==t['B'] and t['A']['bytes']>0 and t['A']['files']>0
        digest(t['A']['sha256'])
    for r in range(1,9):
        assert {(b['pair_kind'],b['workload'],b['scope']) for b in schedule if b['round']==r}=={(k,n,s) for k in KINDS for n in NAMES for s in SCOPES}
    observed={};armrows={}
    for i,(plan,pair) in enumerate(zip(schedule,pairs),1):
        assert pair['block_index']==i and all(pair[k]==plan[k] for k in ('round','pair_kind','workload','scope','order'))
        n,s,k=plan['workload'],plan['scope'],plan['pair_kind']
        armset=['A0','A1'] if k=='A/A' else ['A','B'];assert set(plan['order'])==set(armset) and len(plan['order'])==2
        members={}
        for j,row in enumerate(rows[2*(i-1):2*i],1):
            assert row['block_index']==i and row['member_index']==j and row['arm']==plan['order'][j-1]
            assert all(row[a]==plan[a] for a in ('round','pair_kind','workload','scope','order'))
            want=expected[n,s]
            assert all(row[a]==want[a] for a in ('input_wasm_sha256','input_wasm_bytes','compile_args'))
            assert row['arch']==meta['arch'] and row['os']==meta['os']
            metric(row);members[row['arm']]=row
        old,new=(members[a] for a in armset)
        assert old['generated_rs_bytes']==new['generated_rs_bytes']
        t=Fraction(new['elapsed_ns'],old['elapsed_ns']);rss=Fraction(new['generate']['peak_kib'],old['generate']['peak_kib'])
        assert close(pair['time_ratio'],t) and close(pair['rss_ratio'],rss)
        observed.setdefault((n,s,k),[]).append((t,rss,plan['order'][0]==armset[0]))
        if k=='A/B':
            for arm,row in members.items():armrows.setdefault((n,s,arm),[]).append(metric(row))
    compact=[];all_gate=True
    for ni,n in enumerate(NAMES):
        for si,s in enumerate(SCOPES):
            matches=[r for r in stats if (r['workload'],r['scope'])==(n,s)];assert len(matches)==1;r=matches[0]
            aa,ab=[observed[n,s,k] for k in KINDS]
            for k,group in zip(KINDS,(aa,ab)):
                assert len(group)==8 and sum(x[2] for x in group)==4
                check_stat(r[k]['time_ratio'],[x[0] for x in group]);check_stat(r[k]['rss_ratio'],[x[1] for x in group])
            a,b=armrows[n,s,'A'],armrows[n,s,'B'];assert len(a)==len(b)==8
            a_metrics=list(zip(*a));b_metrics=list(zip(*b))
            for arm,values in [('A',a_metrics),('B',b_metrics)]:
                for key,metric_values in zip(('wasm_mb_per_s','peak_rss_per_wasm_byte','rust_bytes_per_wasm_byte'),values):check_stat(r[arm][key],metric_values)
            assert len(set(a_metrics[2]+b_metrics[2]))==1
            speeds,rsses,sizes=b_metrics
            time_gate=statistics.median([x[0] for x in ab]) <= (Fraction(11,10) if n=='lua' else Fraction(21,20))
            initial=(statistics.median(speeds)>=10 and statistics.median(rsses)<=20 and statistics.median(sizes)<=30) if s=='full-module' else None
            # Exact rational gate, never rounded display.
            assert r['candidate_time_gate'] is time_gate
            if initial is not None:assert r['candidate_initial_medians_gate'] is initial
            counts=[sum(x>=10 for x in speeds),sum(x<=20 for x in rsses),sum(x<=30 for x in sizes)]
            assert counts==[r['B'][k] for k in ('count_initial_speed_gte_10','count_initial_rss_lte_20','count_initial_size_lte_30')]
            all_gate=all_gate and time_gate and initial is not False
            compact.append([ni,si,dist(speeds),dist(rsses),disp(statistics.median(sizes)),[disp(statistics.median(x)) for x in a_metrics[:2]],dist([x[0] for x in ab]),sum(not Fraction(19,20)<=x[0]<=Fraction(21,20) for x in aa),counts,time_gate,initial])
    return {'seed':seed,'rows':compact,'all_gate':all_gate,'raw':[sha(d/'rows.jsonl'),sha(d/'pairs.jsonl'),sha(d/'tree-receipts.jsonl')]}
def make_summary(root,materials):
    manifest=read(root/'artifact-manifest.json')
    assert manifest['includes_compiler_or_generated_source'] is False
    files={p.relative_to(root).as_posix():p for p in root.rglob('*') if p.is_file() and p.name!='artifact-manifest.json'}
    assert set(files)==set(manifest['files']) and all(not p.is_symlink() and sha(p)==digest(manifest['files'][n]) for n,p in files.items())
    assert sum(p.stat().st_size for p in files.values())==manifest['bytes_before_manifest']
    assert sum(p.stat().st_size for p in files.values())+(root/'artifact-manifest.json').stat().st_size<=8*1024**2
    pins=read(materials/'source-pins.json');identity=read(root/'identity.json');c=read(root/'experiment-completion.json')
    assert c['identity_sha256']==sha(root/'identity.json') and c['test_receipt_sha256']==sha(root/'focused-tests.json')
    assert c['status']=='experiment_complete_not_adopted' and c['candidate_adopted'] is False and c['same_runner'] is True and c['sample_exclusions']==0
    assert tuple(c[k] for k in ('timed_rows','pairs','warmups','strict_report_validator_sets','output_tree_checks','ordinary_focused_tests','baseline_positive_exports'))==(640,320,40,64,80,31,4)
    assert c['seeds']==list(SEEDS) and c['intentional_wrong_value_rejected'] is True
    assert identity['baseline_commit']==pins['remote_baseline'] and identity['baseline_tree']==pins['baseline_tree'] and identity['candidate_tree']==pins['candidate_tree'] and identity['negative_tree']==pins['negative_tree'] and identity['lock_sha256']==pins['lock_sha256']
    assert identity['input_pins_sha256']==pins['input_pin_digest']==sha(materials/'input-pins.jsonl') and identity['same_runner'] is True
    assert len({digest(identity[k]) for k in ('baseline_sha256','candidate_sha256','negative_sha256')})==3
    resource=read(root/'resource-summary.json')
    assert resource['failure'] is None and resource['candidate_adopted'] is False
    assert tuple(resource[k] for k in ('min_free_bytes','min_ram_bytes','max_growth_bytes','max_target_bytes'))==(42*1024**3//10,4*1024**3,768*1024**2,256*1024**2)
    steps=resource['steps'];assert all(s['exit']==0 and s['guard'] is None for s in steps)
    steps_by_name={s['name']:s for s in steps};assert len(steps_by_name)==len(steps)
    flags=[]
    for file,which in [('reference','baseline'),('candidate','candidate'),('negative','negative')]:
        b=read(root/(file+'-build.json'));step=steps_by_name[file]
        assert b['actual_root_compiled'] is True and b['fresh_target'] is True and b['exit']==0
        assert b['commit']==identity[which+'_commit'] and b['tree']==identity[which+'_tree'] and b['binary_sha256']==identity[which+'_sha256'] and b['source_lock_sha256']==identity['lock_sha256']
        assert 0<step['target_final_stable_bytes']<=256*1024**2 and step['target_disk_bytes_max']<=256*1024**2
        flags.append(b['flags'])
    assert flags[0]==flags[1]==flags[2]
    for seed in SEEDS:assert 'seed-'+str(seed) in steps_by_name
    tests=read(root/'focused-tests.json')
    assert [(x['stage'],x['passed']) for x in tests]==[('partition',1),('output',5),('runtime',22),('entry-local',1),('fuel',1),('deadline',1)]
    assert all(x['failed']==x['ignored']==0 and steps_by_name['test-'+x['stage']]['raw_log_sha256']==x['raw_log_sha256'] for x in tests)
    pos=read(root/'baseline-witness.json');neg=read(root/'negative-witness.json')
    assert pos['binary_sha256']==identity['baseline_sha256'] and neg['binary_sha256']==identity['negative_sha256'] and pos['fixture_sha256']==neg['fixture_sha256']==identity['fixture_sha256']
    assert pos['positive_pass'] is True and [(x['export'],x['oracle_matches']) for x in pos['rows']]==[(x,True) for x in ('nullable_default','scalar_default','nullable_trap','first_unreachable')]
    assert neg['positive_oracle_rejected'] is True and neg['wrong_value_witness'] is True and neg['exit']==0 and neg['actual']=='[0]' and neg['expected']=='[1]'
    assert all(k in steps_by_name for k in ('baseline-witness','negative-witness'))
    expected={(r['workload'],r['scope']):r for r in lines(materials/'input-pins.jsonl')}
    assert set(expected)=={(n,s) for n in NAMES for s in SCOPES}
    outcomes=[evaluate_seed(root,pins,identity,expected,seed) for seed in SEEDS]
    return {'kind':'ordinary_same_runner_experiment_complete_not_adopted','counts':[640,320,40,64,80,31,4,1],'count_fields':['rows','pairs','warmups','strict_report_sets','tree_checks','ordinary_tests','baseline_exports','mutant_wrong_value_rejected'],'identity':[digest(identity[k]) for k in ('baseline_tree','candidate_tree','negative_tree','baseline_sha256','candidate_sha256','negative_sha256','lock_sha256')],'artifact_manifest_sha256':sha(root/'artifact-manifest.json'),'workloads':NAMES,'scopes':SCOPES,'row_fields':['workload','scope','B_MBps[min,med,max]','B_RSSx[min,med,max]','B_sourcex_med','A_MBps_RSSx_med','AB_time_ratio[min,med,max]','AA_outside_5pct','B_initial_individual_pass_counts_speed_rss_size','AB_time_gate','full_initial_median_gate'],'raw_fields':['rows_sha','pairs_sha','trees_sha'],'seeds':outcomes,'both_candidate_gates_pass':all(x['all_gate'] for x in outcomes),'candidate_adopted':False,'sample_exclusions':0}
def main():
    assert len(sys.argv)==3
    try:
        data=make_summary(Path(sys.argv[1]),Path(sys.argv[2]))
        seeds=data.pop('seeds')
        # Check all evidence and all output bounds before publishing any
        # success; separate numeric lines make each seed independently legible.
        records=[PREFIX+json.dumps(data,sort_keys=True,separators=(',',':'),allow_nan=False)]
        records.extend('IGATA_EARLY_DROP_EXPERIMENT_SEED '+json.dumps(x,sort_keys=True,separators=(',',':'),allow_nan=False) for x in seeds)
        assert len(records)==3 and all(len(x.encode())<=4096 for x in records)
        for line in records:print(line,flush=True)
    except Exception as exc:
        print('IGATA_EARLY_DROP_EXPERIMENT_SUMMARY_UNAVAILABLE '+type(exc).__name__,flush=True);sys.exit(1)
if __name__=='__main__':main()
