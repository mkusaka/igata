#!/usr/bin/env python3
"""Pure allowlisted compact output only after complete, hash-validated artifact."""
import json,re,sys
from pathlib import Path
from guard import sha,MAX_ARTIFACT
def read(p):return json.loads(p.read_text())
def hash_ok(s):return type(s) is str and re.fullmatch('[a-f0-9]{64}',s) is not None
def num(v):assert type(v) is int and v>=0;return v
def emit(name,values):
    line='IGATA_I32_HELPER_'+name+' '+json.dumps(values,sort_keys=True,separators=(',',':'))
    assert len(line.encode())<=4096
    return line
def reports(out,materials):
    assert not (out/'failure.json').exists()
    manifest=read(out/'artifact-manifest.json');actual={f.relative_to(out).as_posix():f for f in out.rglob('*') if f.is_file() and f.name!='artifact-manifest.json'}
    assert set(actual)==set(manifest['files']) and all(not f.is_symlink() and sha(f)==manifest['files'][n] for n,f in actual.items())
    assert sum(f.stat().st_size for f in actual.values())==manifest['bytes_before_manifest']
    assert manifest['bytes_before_manifest']+(out/'artifact-manifest.json').stat().st_size<=MAX_ARTIFACT
    identity=read(out/'identity.json');done=read(out/'experiment-completion.json');pins=read(materials/'source-pins.json')
    assert done['status']=='actual_structural_experiment_complete_not_adopted' and done['candidate_adopted'] is False and done['timed'] is False
    assert done['identity_sha256']==sha(out/'identity.json') and done['normalized_summary_sha256']==sha(out/'normalized/summary.json') and done['ordinary_receipt_sha256']==sha(out/'ordinary/ordinary-receipt.json')
    assert identity['baseline_commit']==pins['remote_baseline'] and identity['baseline_tree']==pins['baseline_tree'] and identity['candidate_tree']==pins['candidate_tree'] and identity['negative_tree']==pins['negative_tree']
    assert identity['lock_sha256']==pins['source_hashes']['Cargo.lock'] and identity['input_pins_sha256']==pins['input_pins_sha256'] and identity['same_runner'] is True and identity['timed'] is False
    for k in ('baseline_commit','baseline_tree','candidate_commit','candidate_tree','negative_commit','negative_tree','baseline_sha256','candidate_sha256','negative_sha256','lock_sha256','input_pins_sha256'):assert hash_ok(identity[k])
    assert len({identity[k] for k in ('baseline_sha256','candidate_sha256','negative_sha256')})==3
    resource=read(out/'resource-summary.json');assert resource['failure'] is None and all(x['guard'] is None and x['exit']==0 for x in resource['steps'])
    assert (done['normalized_pairs'],done['ordinary_cases_per_arm_per_layout'],done['ordinary_layouts'],done['exact_fuel_trap_values_per_layout'],done['c_source_positive'],done['c_source_named_negative'],done['i32_actual_ordinary_cases'])==(10,5328,2,6048,182,3,1008)
    assert done['actual_width_mutant_rejected'] is True
    lines=[emit('IDENTITY',{**{k:identity[k] for k in ('baseline_commit','baseline_tree','candidate_commit','candidate_tree','negative_commit','negative_tree','baseline_sha256','candidate_sha256','negative_sha256','lock_sha256','input_pins_sha256')},'artifact_manifest_sha256':sha(out/'artifact-manifest.json'),'candidate_adopted':False,'timed':False})]
    n=read(out/'normalized/summary.json');assert n['pair_count']==10 and n['all_equivalent'] and n['timed'] is False and n['raw_pair_sha256']==sha(out/'normalized/pairs.jsonl')
    assert n['reference_sha256']==identity['baseline_sha256'] and n['candidate_sha256']==identity['candidate_sha256']
    seen=set()
    for r in n['pairs']:
        name,scope=r['workload'],r['scope'];assert name in pins['fixtures'] and scope in ('full-module','entry-filtered') and (name,scope) not in seen
        seen.add((name,scope));assert r['exact_structural_normalization'] is True and num(r['expanded_calls'])>0 or (scope=='entry-filtered' and r['exact_structural_normalization'] is True)
        assert num(r['wasm_bytes'])==pins['fixtures'][name]['bytes']
        assert num(r['B_rust_bytes'])-num(r['A_rust_bytes'])==r['B_minus_A_bytes']
        h={k:r[k] for k in ('A_tree_sha256','B_tree_sha256','normalized_flat_sha256')};assert all(hash_ok(x) for x in h.values())
        lines.append(emit('SIZE',{'workload':name,'scope':scope,**{k:r[k] for k in ('wasm_bytes','A_rust_bytes','B_rust_bytes','B_minus_A_bytes','expanded_calls')},**h,'structural_equivalent':True,'timed':False}))
    assert len(seen)==10
    for group,names in (('optimizer',('selector','comparison','take','take_bridge','emit_push','resolve','terminal')),('tla',('worker','worker_reply','wait_protocol'))):
        assert set(done[group])==set(names)
        for name in names:
            cases=done[group][name];assert 'positive' in cases and len(cases)>1
            assert cases['positive']['exit']==cases['positive']['errors']==0
            vals=[]
            for k,r in sorted(cases.items()):
                assert re.fullmatch('[a-zA-Z0-9_-]{1,120}',k) and set(r)=={'verified','errors','exit'}
                if k!='positive':assert r['exit']==1 and r['errors']>0
                vals.append([k,num(r['verified']),num(r['errors']),num(r['exit'])])
            lines.append(emit('SOURCE_PROOF',{'group':group,'name':name,'cases':vals}))
    assert done['d_proof_stages']==['i32','countdown','typed-control','countdown-failure','countdown-failure-frame','downstream-chain','memory','memory-helpers','typed-scalar']
    assert done['d_ordinary_stages']==['i32','countdown','typed-control','downstream-chain','memory','memory-helpers','typed-scalar']
    assert set(done['d_proof_results'])==set(done['d_proof_stages']) and set(done['d_ordinary_results'])==set(done['d_ordinary_stages'])
    for name in done['d_proof_stages']:
        d=done['d_proof_results'][name];assert hash_ok(d['evidence_sha256']) and d['evidence_sha256']==sha(out/'proofs'/name/'evidence.json')
        vals=d['proof_result_counts'];assert vals and all(len(x)==3 and all(type(v) is int and v>=0 for v in x) and x[2] in (0,1) and (x[1]==0)==(x[2]==0) for x in vals)
        lines.append(emit('ACTUAL_PROOF',{'name':name,'evidence_sha256':d['evidence_sha256'],'proof_result_counts':vals}))
    for name in done['d_ordinary_stages']:
        d=done['d_ordinary_results'][name];path=out/'proofs'/name/('chain/ordinary-evidence.json' if name=='downstream-chain' else 'ordinary-evidence.json')
        assert hash_ok(d['receipt_sha256']) and d['receipt_sha256']==sha(path)
        lines.append(emit('ACTUAL_ORDINARY',{'name':name,'receipt_sha256':d['receipt_sha256'],**({'cases':num(d['cases'])} if 'cases' in d else {})}))
    o=read(out/'ordinary/ordinary-receipt.json');assert o['executables']=={'reference':identity['baseline_sha256'],'candidate':identity['candidate_sha256'],'negative':identity['negative_sha256']}
    assert [(r['mode'],r['actual'],r['positive_oracle_matches'],r['exit']) for r in o['direct_helper_width_witness']]==[('candidate',[1,0,4294967295],True,0),('negative',[4294967297,0,8589934591],False,0)]
    lines.append(emit('COMPLETE',{'normalized_pairs':10,'ordinary_fixture_cases_each_arm_each_layout':5328,'ordinary_layouts':2,'exact_fuel_trap_values_each_layout':6048,'actual_width_mutant_rejected':True,'candidate_direct':[1,0,4294967295],'negative_direct':[4294967297,0,8589934591],'c_source_positive':182,'c_source_named_negative':3,'d_proof_stages':9,'d_ordinary_stages':7,'i32_actual_ordinary_cases':1008,'candidate_adopted':False,'timed':False,'completion_sha256':sha(out/'experiment-completion.json')}))
    return lines
def main():
    assert len(sys.argv)==3
    for line in reports(Path(sys.argv[1]),Path(sys.argv[2])):print(line,flush=True)
if __name__=='__main__':main()
