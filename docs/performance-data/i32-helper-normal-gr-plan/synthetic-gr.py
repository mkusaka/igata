"""Synthetic complete G/R postprocess controls; no actual driver/compiler/runtime/solver."""
import ast,base64,copy,hashlib,json,os,re,subprocess,sys,tempfile
from pathlib import Path
from guard import put,sha
from gr_gate import *
ROOT=Path(__file__).resolve().parent
ID={'A':'a'*64,'B':'b'*64}
TREE='fbedfd356fcd6b3c8da325a58c6e0d7cc2bc6a43889e43289119d11ec2b576d0'
PIN={(x['workload'],x['scope']):x for x in (json.loads(y) for y in (ROOT/'input-pins.jsonl').read_text().splitlines())}
def h(data=b'mock'):return hashlib.sha256(data).hexdigest()
def norm(a=100,b=95,calls=3):
    return {'normalized_flat_sha256':h(),'reference_flat_sha256':h(),'other_files_exact':True,'runtime_exact_after_helper_removal':True,'expanded_helper_calls':calls,'reference_rust_bytes':a,'candidate_rust_bytes':b}
def jl(p,rows):p.write_text(''.join(json.dumps(x,sort_keys=True)+'\n' for x in rows))
def reject(fn):
    try:fn()
    except (AssertionError,KeyError,ValueError,StopIteration,FileNotFoundError):return
    raise AssertionError('invalid synthetic evidence accepted')
def tamper(file,transform,fn,lines=False):
    old=file.read_bytes();d=readlines(file) if lines else read(file);transform(d)
    if lines:jl(file,d)
    else:file.write_text(json.dumps(d))
    try:reject(fn)
    finally:file.write_bytes(old)
def gen(root,seed):
    root.mkdir();schedule=fixed_schedule(seed);rows=[];pairs=[];trees=[]
    sizes={(n,s):{'A':PIN[n,s]['input_wasm_bytes']*10,'B':PIN[n,s]['input_wasm_bytes']*9} for n in NAMES for s in SCOPES}
    for n in NAMES:
        for s in SCOPES:
            for jobs in ((None,1,4,9) if n=='lua' else (None,)):
                z=sizes[n,s];trees.append({'workload':n,'scope':s,'explicit_jobs':jobs,'same_arm_repeat_tree_equal':True,'same_arm_inplace_mtime_equal':True,'raw_size_delta_bytes':z['B']-z['A'],'raw_rust_bytes':z,'normalized':norm(z['A'],z['B']), 'A':{'sha256':h(b'A'),'files':2,'bytes':z['A']},'B':{'sha256':h(b'B'),'files':2,'bytes':z['B']}})
    for i,block in enumerate(schedule,1):
        n,s=block['workload'],block['scope'];p=PIN[n,s];members={}
        for j,arm in enumerate(block['order'],1):
            z=sizes[n,s]['B' if arm=='B' else 'A'];elapsed=p['input_wasm_bytes']*50;peak=1000
            v={'workload':n,'scope':s,'arm':arm,'round':block['round'],'pair_kind':block['pair_kind'],'order':block['order'],'block_index':i,'member_index':j,'arch':'x86_64','os':'Linux','input_wasm_bytes':p['input_wasm_bytes'],'input_wasm_sha256':p['input_wasm_sha256'],'compile_args':p['compile_args'],'generated_rs_bytes':z,'rust_bytes_per_wasm_byte':round(z/p['input_wasm_bytes'],3),'generate':{'ms':round(elapsed/1e6,3),'peak_kib':peak,'wasm_mb_per_s':round(p['input_wasm_bytes']*1000/elapsed,6),'peak_rss_per_wasm_byte':round(peak*1024/p['input_wasm_bytes'],3)},'elapsed_ns':elapsed,'start_monotonic_ns':i*100+j}
            members[arm]=v;rows.append(v)
        a,b=(members['A0'],members['A1']) if block['pair_kind']=='A/A' else (members['A'],members['B'])
        pairs.append({**block,'block_index':i,'time_ratio':b['elapsed_ns']/a['elapsed_ns'],'rss_ratio':b['generate']['peak_kib']/a['generate']['peak_kib'],'raw_size_delta_bytes':b['generated_rs_bytes']-a['generated_rs_bytes']})
    put(root/'schedule.json',schedule);jl(root/'rows.jsonl',rows);jl(root/'pairs.jsonl',pairs);jl(root/'tree-receipts.jsonl',trees)
    jl(root/'warmup.jsonl',[{'binary':a,'workload':n,'scope':s,'exit':0,'timed':False} for a in ('A','B') for n in NAMES for s in SCOPES])
    put(root/'metadata.json',{'seed':seed,'compiler_sha256':ID,'candidate_tree':TREE})
    put(root/'completion.json',{'rows':320,'pairs':160,'warmups':20,'strict_report_validator_sets':32,'output_tree_checks':16})
    (root/'validator.txt').write_text('32 strict ten-row reports validated\n')
    g=check_generation(root,seed,PIN,ID);put(root/'strict-gate.json',g);return g
def metric(o=b'mock stdout',e=b'mock stderr'):
    return {'exit':0,'elapsed_ns':12345,'peak_kib':1024,'stdout_sha256':h(o),'stderr_sha256':h(e)}
def runtime(root):
    root.mkdir()
    structure=[];build=[];pairs=[];external=[];startup={}
    for fixture in CASES:
        inp='0105bd71653cbbd8c057087f6beca37e05ce1cf0a0e47db07aa972e0f3a31cae' if fixture=='legacy' else h(b'fixture')
        structure.append({'kind':fixture,'input_wasm_sha256':inp,'driver_sha256':h(),'guest_lock_sha256':h(),'A_raw_tree_sha256':h(b'A'),'B_raw_tree_sha256':h(b'B'),'same_arm_regeneration_identity':True,'normalized':norm()})
        for arm in ('A','B'):
            for round_ in (1,2,3):
                build.append({'kind':fixture,'arm':arm,'round':round_,'fresh_target':True,'actual_root_compiled':True,'section':{'binary_sha256':h(b'bin'),'binary_bytes':123,'objdump_sha256':h(b'asm')},'source_lock_sha256':h(),'fresh':metric(),'unchanged':metric()})
    for fixture,seed,round_,kind,arms in runtime_schedule():
        mapping={}
        for arm in arms:
            rows=[{'case':c,'sample':i,'warmup':i<3,'native_ns':100,'guest_ns':102 if arm=='B' else 100,'result':(j*1000+i),'fuel':4+N*COST[c]} for j,c in enumerate(CASES[fixture]) for i in range(TOTAL)]
            mapping[arm]={'init_ns':10,'rows':rows,'measure':metric(canonical_runtime_stdout(10,rows))}
        ratios={c:1.02 if kind=='A/B' else 1.0 for c in CASES[fixture]}
        pairs.append({'fixture':fixture,'seed':seed,'round':round_,'pair_kind':kind,'order':arms,'members':mapping,'p50_ratios':ratios,'exact_semantic_trace_equal':True})
    for seed in SEEDS:
        records=[{'case':c,'sample':i,'warmup':i<3,'result':j*1000+i,'native_c_ns':100,'v8_ns':100,'wasmtime_ns':100} for j,c in enumerate(CASES['legacy']) for i in range(TOTAL)]
        external.append({'schedule_seed':seed,'input_sha256':structure[0]['input_wasm_sha256'],'native_c_build':metric(),'records':records})
        startup[str(seed)]={a:{k:[1000]*101 for k in ('fresh_inner_ns','fresh_process_ns','warm_inner_ns')} for a in ('A','B')}
    bounds=[]
    for a in (0,1,0x80000000,2**32-1,2**32,2**64-1):
        for n in (1,2,17):
            cost=4+11*n;s=a&0xffffffff
            for i in range(n,0,-1):s=(s+i)&0xffffffff;s=((s<<5)|(s>>27))&0xffffffff
            for f in (0,cost-1,cost,cost+1):bounds.append([a,n,f,int(f>=cost),max(0,f-cost),s])
    for f,data in [('structures',structure),('builds',build),('runtime-pairs',pairs),('external',external),('startup',startup),('helper-boundaries',{'equal':True,'raw_and_typed_checks_per_arm':144,'rows':bounds})]:put(root/(f+'.json'),data)
    comp={'actual':True,'fixtures':['legacy','helper-heavy'],'fresh_builds':12,'runtime_pairs':32,'external_series':2,'startup_windows':2,'candidate_adopted':False,'p04_isolation_measured':False,'compiler_sha256':ID}
    for k in ('structures','builds','runtime_pairs','external','startup'):comp[k+'_sha256']=sha(root/(k.replace('_','-')+'.json'))
    put(root/'completion.json',comp)
    return check_runtime(root,ID)
def ordinary(root):
    root.mkdir();shape={'reference':{k:{} for k in ('nested','alias','choice','typed_choice','trapping')},'candidate':{k:{} for k in ('nested','alias','choice','typed_choice','trapping')}}
    rs=[];txt='actual i32 helper cases: 5328\nexact ordered fuel and trap trace: '+json.dumps([0]*6048)+'\n'
    for s in (0,2):
        f=root/f'common-trace-{s}.txt';f.write_text(txt)
        rs.append({'actual_shape':{**shape,'shards':s},'full_unsharded_normalization':norm() if s==0 else None,'cases_per_arm':5328,'exact_fuel_trap_values':6048,'actual_trace_sha256':sha(f)})
    put(root/'ordinary-receipt.json',{'actual':True,'executables':{'reference':ID['A'],'candidate':ID['B']},'candidate_adopted':False,'timed':False,'new_width_mutant_executed':False,'historical_width_mutant_scope_unchanged':True,'ordinary_fixture_comparisons':rs,'direct_positive_witness':{'actual':[1,0,4294967295],'exit':0}})
    return check_ordinary(root,ID)
def filtered(root):
    root.mkdir();rows=[];raw=b'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n';m=metric(raw)
    for n in NAMES:
        p=PIN[n,'entry-filtered'];side={'tests':[1,0,0],'lock_sha256':h(b'lock'),'fresh_target':True,'measure':m,'raw_test_stdout_b64':base64.b64encode(raw).decode(),'raw_test_stderr_sha256':m['stderr_sha256']}
        rows.append({'workload':n,'scope':'entry-filtered','input_sha256':p['input_wasm_sha256'],'compile_args':p['compile_args'],'normalized':norm(),'build_plus_test_not_pure_build':True,'A':side,'B':side})
    put(root/'completion.json',{'actual':True,'compiler_sha256':ID,'candidate_adopted':False,'rows':rows})
    return check_filtered(root,ID,PIN)
def main():
    with tempfile.TemporaryDirectory(prefix='igata-gr-synthetic-',dir=os.environ.get('TMPDIR','/tmp')) as temp:
        out=Path(temp);gs=[gen(out/str(s),s) for s in SEEDS];rt=runtime(out/'runtime');o=ordinary(out/'ordinary');f=filtered(out/'filtered')
        # Additional exact historical standard report checker on synthetic rows only.
        assert len(sys.argv)==2, 'supply immutable matching benchmark source root'
        source=Path(sys.argv[1]);plan=read(ROOT/'i32-helper-normal-performance-source-pins.json')
        for rel in ('scripts/workloads/check-generation.cjs','scripts/perf.sh','tests/fixtures/mix.wat'):
            assert sha(source/rel)==plan['harness_sha256_unchanged_by_ghost_delta'][rel]
        js=r'''const fs=require("node:fs");const {splitReports}=require(process.argv[1]);
const rows=fs.readFileSync(process.argv[2],"utf8").trim().split("\n").map(JSON.parse);
let groups=new Map();for(const r of rows){const k=JSON.stringify([r.round,r.pair_kind,r.arm]);if(!groups.has(k))groups.set(k,[]);groups.get(k).push(r);}
if(groups.size!==32)throw Error("expected 32 validator sets");for(const group of groups.values())splitReports(group);
console.log(groups.size);'''
        sets=0
        for seed in SEEDS:
            result=subprocess.check_output(['node','-e',js,source/'scripts/workloads/check-generation.cjs',out/str(seed)/'rows.jsonl'],text=True,timeout=10)
            sets+=int(result.strip())
        assert sets==64
        # Execute only pure source-string extractor using exact pinned source text, no Wasmtime/guest.
        code=ast.parse((ROOT/'runtime.py').read_text());fn=next(x for x in code.body if isinstance(x,ast.FunctionDef) and x.name=='legacy_fixture')
        ns={'re':re,'N':N,'SAMPLES':SAMPLES,'TOTAL':TOTAL}
        exec(compile(ast.Module(body=[fn],type_ignores=[]),'<pure-source-extractor>','exec'),ns)
        wat,runner=ns['legacy_fixture'](source)
        assert all(('export "'+c+'"') in wat for c in ('mix','ring','calls')) and 'const N: u32 = 50000;' in runner
        legacy_wat_sha=h(wat.encode());legacy_runner_sha=h(runner.encode())
        gdir=out/str(SEEDS[0]);checks=0
        def g():check_generation(gdir,SEEDS[0],PIN,ID)
        for file,fn,lines in [('rows.jsonl',lambda x:x.pop(),True),('rows.jsonl',lambda x:x[0].update(input_wasm_sha256='0'*64),True),('rows.jsonl',lambda x:x[0].update(generated_rs_bytes=1),True),('pairs.jsonl',lambda x:x[0].update(time_ratio=7),True),('schedule.json',lambda x:x[0].update(order=list(reversed(x[0]['order']))),False),('tree-receipts.jsonl',lambda x:x[0]['normalized'].update(normalized_flat_sha256='0'*64),True),('tree-receipts.jsonl',lambda x:x[0].update(same_arm_repeat_tree_equal=False),True)]:
            tamper(gdir/file,fn,g,lines);checks+=1
        # Update completion hash in mock tampering so deeper runtime content gates are actually exercised.
        rdir=out/'runtime'
        def runtime_tamper(file,transform):
            f=rdir/(file+'.json');c=rdir/'completion.json';old=f.read_bytes();oldc=c.read_bytes()
            d=read(f);transform(d);f.write_text(json.dumps(d))
            comp=read(c);k=file.replace('-','_')+'_sha256'
            if k in comp:comp[k]=sha(f);c.write_text(json.dumps(comp))
            try:reject(lambda:check_runtime(rdir,ID))
            finally:f.write_bytes(old);c.write_bytes(oldc)
        runtime_tamper('runtime-pairs',lambda x:x[0]['members'][x[0]['order'][0]]['rows'][0].update(fuel=0));checks+=1
        runtime_tamper('runtime-pairs',lambda x:x.pop());checks+=1
        runtime_tamper('runtime-pairs',lambda x:x[0].update(order=list(reversed(x[0]['order']))));checks+=1
        runtime_tamper('helper-boundaries',lambda x:x['rows'].__setitem__(0,x['rows'][1]));checks+=1
        runtime_tamper('external',lambda x:x[0]['records'][0].update(result=999));checks+=1
        runtime_tamper('startup',lambda x:x[str(SEEDS[0])]['A']['fresh_inner_ns'].pop());checks+=1
        tamper(out/'ordinary'/'ordinary-receipt.json',lambda x:x.update(new_width_mutant_executed=True),lambda:check_ordinary(out/'ordinary',ID));checks+=1
        tamper(out/'filtered'/'completion.json',lambda x:x['rows'][0]['A'].update(tests=[0,0,0]),lambda:check_filtered(out/'filtered',ID,PIN));checks+=1
        assert checks==15
        put(out/'identity.json',{'compiler_sha256':ID,'candidate_tree':TREE})
        put(out/'resource-summary.json',{'failure':False,'steps':[{'exit':0,'guard':None}]})
        put(out/'ordinary-gate.json',o);put(out/'runtime-gate.json',rt);put(out/'filtered-gate.json',f)
        comp={'status':'actual_normal_GR_complete_not_adopted','identity':ID,'generation_rows':640,'generation_pairs':320,'structural_cells':32,'initial_all_full_medians_both_windows':all(x['initial_all_full_medians'] for x in gs),'long_all_full_medians_both_windows':all(x['long_all_full_medians'] for x in gs),'generation_paired_time_gate_both_windows':all(x['time_gate_all'] for x in gs),'ordinary':o,'runtime_build_gate':rt['all_build_gate'],'runtime_regression_gate':rt['all_runtime_gate'],'filtered':f,'P04_isolation_measured':False,'candidate_adopted':False,'timed':True,'identity_sha256':sha(out/'identity.json')}
        put(out/'GR-completion.json',comp)
        put(out/'artifact-manifest.json',{'files':{p.relative_to(out).as_posix():sha(p) for p in sorted(out.rglob('*')) if p.is_file()}})
        proc=subprocess.run([sys.executable,'-B',ROOT/'success-report.py',out,ROOT],check=True,text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=20)
        lines=proc.stdout.splitlines();assert sum(x.startswith('IGATA_I32_GR_GENERATION ') for x in lines)==20 and lines[-1].startswith('IGATA_I32_GR_COMPLETE ') and all(len(x.encode())<=4096 for x in lines)
        print(json.dumps({'status':'synthetic_only_full_GR_postprocessing_PASS','generation_rows':640,'generation_pairs':320,'structural_cells':32,'guest_builds':12,'runtime_pairs':32,'external_series':2,'startup_windows':2,'filtered_workloads':5,'rejected_controls':checks,'compact_report_lines':len(lines),'synthetic_summary_sha256':h(proc.stdout.encode()),'actual_compiler_runtime_benchmark_or_workflow_executed':False,'actual_standard_JSON_validator_sets_on_synthetic_rows':sets,'legacy_wat_sha256':legacy_wat_sha,'legacy_runner_sha256':legacy_runner_sha},sort_keys=True))
if __name__=='__main__':main()
