#!/usr/bin/env python3
"""Synthetic completion+report schema controls. No compiler, solver or network execution."""
import copy,json,sys,tempfile
from pathlib import Path
from run import complete,OPTIMIZER,TLA,D_PROOFS,D_ORDINARY,MATERIALS
from guard import sha,put
from importlib.util import spec_from_file_location,module_from_spec
ROOT=Path(__file__).resolve().parent
spec=spec_from_file_location('report',ROOT/'success-report.py');report=module_from_spec(spec);spec.loader.exec_module(report)
def read(p):return json.loads(p.read_text())
def wr(p,x):
    p.parent.mkdir(parents=True,exist_ok=True);p.write_text(json.dumps(x,sort_keys=True)+'\n')
def manifest(out):
    f=out/'artifact-manifest.json'
    if f.exists():f.unlink()
    files={x.relative_to(out).as_posix():sha(x) for x in out.rglob('*') if x.is_file()}
    wr(f,{'files':files,'bytes_before_manifest':sum((out/n).stat().st_size for n in files)})
def prepared(out,pins):
    ident={'baseline_commit':pins['remote_baseline'],'baseline_tree':pins['baseline_tree'],'candidate_commit':'c'*64,'candidate_tree':pins['candidate_tree'],'negative_commit':'d'*64,'negative_tree':pins['negative_tree'],'baseline_sha256':'a'*64,'candidate_sha256':'b'*64,'negative_sha256':'1'*64,'lock_sha256':pins['source_hashes']['Cargo.lock'],'input_pins_sha256':pins['input_pins_sha256'],'same_runner':True,'timed':False}
    wr(out/'identity.json',ident);(out/'normalized').mkdir();(out/'normalized/pairs.jsonl').write_text('synthetic only\n')
    pairs=[{'workload':n,'scope':s,'wasm_bytes':v['bytes'],'A_rust_bytes':1000,'B_rust_bytes':940,'B_minus_A_bytes':-60,'expanded_calls':3 if s=='full-module' else 0,'A_tree_sha256':'2'*64,'B_tree_sha256':'3'*64,'normalized_flat_sha256':'4'*64,'exact_structural_normalization':True} for n,v in pins['fixtures'].items() for s in ('full-module','entry-filtered')]
    wr(out/'normalized/summary.json',{'actual_normalization':True,'all_equivalent':True,'timed':False,'pair_count':10,'full_scope_count':5,'pairs':pairs,'reference_sha256':ident['baseline_sha256'],'candidate_sha256':ident['candidate_sha256'],'raw_pair_sha256':sha(out/'normalized/pairs.jsonl')})
    (out/'ordinary').mkdir();rows=[]
    for i in (0,2):
        p=out/f'ordinary/common-trace-{i}.txt';p.write_text('synthetic trace only\n')
        rows.append({'cases_per_arm':5328,'exact_fuel_trap_values':6048,'actual_trace_sha256':sha(p)})
    wr(out/'ordinary/ordinary-receipt.json',{'executables':{'reference':ident['baseline_sha256'],'candidate':ident['candidate_sha256'],'negative':ident['negative_sha256']},'ordinary_fixture_comparisons':rows,'direct_helper_width_witness':[{'mode':'candidate','actual':[1,0,4294967295],'positive_oracle_matches':True,'exit':0},{'mode':'negative','actual':[4294967297,0,8589934591],'positive_oracle_matches':False,'exit':0}]})
    p=out/'proofs'
    wr(p/'source-helper/negative_named_result.json',{'verified':182,'errors':3,'solver_exit':1,'other_errors':0,'intended_names':['wrong_width','wrong_op','wrong_operand']})
    helper={'helper_body_sha256':pins['helper_body_sha256'],'actual_generation_required':True}
    wr(p/'source-helper/preparation.json',{**helper,'actual_helper_annotation_erasure_exact':True})
    good={'verified':2,'errors':0,'exit':0};bad={'verified':1,'errors':1,'exit':1}
    for n in OPTIMIZER:wr(p/f'optimizer-{n}/evidence.json',{'source_pin':{'commit':ident['candidate_commit']},'source_sha256':pins['source_hashes']['src/lower/expressions.rs'],'cases':{'positive':{'verification':good},'negative':{'verification':bad}}})
    for n in TLA:wr(p/f'tla-{n}/{n}_evidence.json',{'igata_source_pin':{'commit':ident['candidate_commit'],'files':{'src/runtime.rs':{'sha256':pins['source_hashes']['src/runtime.rs']}}},'upstream':{'verified':145},'cases':{'positive':good,'negative':bad}})
    wr(p/'i32/evidence.json',{'igata_binary_sha256':ident['candidate_sha256'],'operators':{n:{'actual_i32_add_helper':helper if n=='add' else None,'results':{'positive':good,'wrong_helper_width':bad} if n=='add' else {'positive':good,'wrong_value':bad}} for n in ('add','mul','and','rotl')}})
    wr(p/'countdown/evidence.json',{'igata_binary_sha256':ident['candidate_sha256'],'actual_i32_add_helper':helper,'results':{'positive':good,'wrong':bad}})
    wr(p/'typed-control/evidence.json',{'status':'verified_named_typed_control_artifact','compiler_sha256':ident['candidate_sha256'],'functions':[{'export':'RepeatUntilZero','actual_i32_add_helper':helper,'results':{'positive':good,'wrong':bad}}]})
    for n in D_PROOFS:
        if not (p/n/'evidence.json').exists():wr(p/n/'evidence.json',{'compiler_sha256':ident['candidate_sha256'],'identifier':{'compiler_sha256':ident['candidate_sha256']},'results':{'positive':good,'wrong':bad}})
    for n in D_ORDINARY:
        f=p/n/('chain/ordinary-evidence.json' if n=='downstream-chain' else 'ordinary-evidence.json')
        wr(f,{'exit':0,'total_cases':5})
    wr(p/'i32/ordinary-evidence.json',{'operators':{n:{'exit':0,'result_and_fuel_cases':252} for n in ('add','mul','and','rotl')}})
    names={'c-source-prepare','c-source-positive','c-source-negative','c-tla-upstream','reference','candidate','negative','normalized-workloads','ordinary-fixture'}|{'c-optimizer-'+n for n in OPTIMIZER}|{'c-tla-'+n for n in TLA}|{'d-proof-'+n for n in D_PROOFS}|{'d-ordinary-'+n for n in D_ORDINARY}
    steps=[{'name':n,'exit':0,'guard':None} for n in sorted(names)];wr(out/'resource-summary.json',{'failure':None,'steps':steps})
    return ident,steps
def control(out,path,mutation,callback,rebuild=False):
    f=out/path;original=f.read_bytes();x=json.loads(original);mutation(x);wr(f,x)
    if rebuild:manifest(out)
    try:callback();raise RuntimeError('unexpected synthetic acceptance: '+path)
    except (AssertionError,KeyError,ValueError):pass
    finally:
        f.write_bytes(original)
        if rebuild:manifest(out)
def main():
    pins=read(ROOT/'source-pins.json')
    with tempfile.TemporaryDirectory(dir='/tmp',prefix='igata-i32-wrapper-synthetic-') as t:
        out=Path(t);ident,steps=prepared(out,pins)
        complete(out,ident,pins,steps);manifest(out)
        lines=report.reports(out,ROOT);assert len(lines)==38 and all(len(x.encode())<=4096 for x in lines)
        count=0
        def c(path,mut):
            nonlocal count
            callback=lambda:complete(out,ident,pins,steps)
            # completion's output is exclusive creation. Remove existing receipt
            # before calling so rejection is not merely due to a preexisting file.
            done=out/'experiment-completion.json';saved=done.read_bytes();done.unlink()
            try:control(out,path,mut,callback)
            finally:
                assert not done.exists();done.write_bytes(saved)
            count+=1
        c('normalized/summary.json',lambda x:x.update(pair_count=9))
        c('normalized/summary.json',lambda x:x['pairs'][0].update(exact_structural_normalization=False))
        c('normalized/summary.json',lambda x:x['pairs'][0].update(expanded_calls=0) if x['pairs'][0]['scope']=='full-module' else None)
        c('ordinary/ordinary-receipt.json',lambda x:x['ordinary_fixture_comparisons'][1].update(cases_per_arm=5327))
        c('ordinary/ordinary-receipt.json',lambda x:x['direct_helper_width_witness'][1].update(positive_oracle_matches=True))
        c('proofs/source-helper/negative_named_result.json',lambda x:x.update(other_errors=1))
        c('proofs/optimizer-resolve/evidence.json',lambda x:x['source_pin'].update(commit='e'*64))
        c('proofs/tla-worker/evidence.json'.replace('/evidence.json','/worker_evidence.json'),lambda x:x['upstream'].update(verified=144))
        c('proofs/i32/evidence.json',lambda x:x['operators']['add'].update(actual_i32_add_helper=None))
        c('proofs/i32/evidence.json',lambda x:x['operators']['add']['results']['wrong_helper_width'].update(errors=0))
        c('proofs/typed-control/evidence.json',lambda x:x.update(compiler_sha256='f'*64))
        c('proofs/memory/evidence.json',lambda x:x.update(compiler_sha256='f'*64))
        def r(path,mut,rebuild=False):
            nonlocal count
            control(out,path,mut,lambda:report.reports(out,ROOT),rebuild=rebuild);count+=1
        r('identity.json',lambda x:x.update(candidate_sha256='0'*64))
        r('experiment-completion.json',lambda x:x.update(candidate_adopted=True),True)
        r('experiment-completion.json',lambda x:x.update(normalized_pairs=9),True)
        r('experiment-completion.json',lambda x:x['optimizer']['resolve']['negative'].update(exit=0),True)
        r('experiment-completion.json',lambda x:x['d_proof_results']['memory'].update(evidence_sha256='3'*64),True)
        assert len(report.reports(out,ROOT))==38
        print(json.dumps({'synthetic_only':True,'complete_wrapper_postprocess':True,'compact_lines_generated':len(lines),'max_line_bytes':max(len(x.encode()) for x in lines),'mutated_controls_rejected':count,'actual_compiler_or_solver_executed':False,'actual_experiment_pass':False},sort_keys=True))
if __name__=='__main__':main()
