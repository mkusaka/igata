#!/usr/bin/env python3
"""Allowlisted success data after the narrow actual proof + ordinary gate only."""
import json,re,sys
from pathlib import Path
from guard import sha,MAX_ARTIFACT
from run import OPS,PRIOR_SHA,require_projection
def read(p):return json.loads(p.read_text())
def hash_ok(v):return type(v) is str and re.fullmatch('[a-f0-9]{64}',v) is not None
def emit(kind,d):
    line='IGATA_I32_DIAGNOSIS_'+kind+' '+json.dumps(d,sort_keys=True,separators=(',',':'))
    assert len(line.encode())<=4096;return line
def reports(out,materials):
    assert not (out/'failure.json').exists()
    meta=read(out/'artifact-manifest.json');actual={f.relative_to(out).as_posix():f for f in out.rglob('*') if f.is_file() and f.name!='artifact-manifest.json'}
    assert set(meta['files'])==set(actual) and all(not f.is_symlink() and sha(f)==meta['files'][n] for n,f in actual.items())
    assert sum(f.stat().st_size for f in actual.values())==meta['bytes_before_manifest'] and meta['bytes_before_manifest']+(out/'artifact-manifest.json').stat().st_size<=MAX_ARTIFACT
    pins=read(materials/'source-pins.json');i=read(out/'identity.json');c=read(out/'experiment-completion.json');b=read(out/'candidate-build.json')
    assert c['status']=='actual_i32_stage_complete_not_adopted' and c['candidate_adopted'] is False and c['timed'] is False and c['total_ordinary_cases']==1008
    assert c['prior_partial_receipt_sha256']==sha(materials/'actual-partial-stage-receipt.json')==PRIOR_SHA and c['prior_experiment_terminal_failure_preserved'] is True
    assert c['prior_diagnosis_receipt_sha256']==sha(materials/'actual-diagnosis-stage-receipt.json')==pins['prior_diagnosis_receipt_sha256']
    assert c['independent_c_bridge_evidence_sha256']==sha(materials/'independent-c-bridge-evidence.json')==pins['independent_c_bridge_evidence_sha256']
    assert c['actual_overlay_erasure_receipt_sha256']==sha(out/'actual-add-overlay-erasure.json')
    projection=read(out/'actual-add-overlay-erasure.json');require_projection(projection,pins,c['proof_results']['add']['cases']['positive']['source_sha256'])
    assert c['identity_sha256']==sha(out/'identity.json') and i['candidate_adopted'] is False and i['timed'] is False
    assert i['baseline_commit']==pins['remote_baseline'] and i['baseline_tree']==pins['baseline_tree'] and i['candidate_tree']==pins['candidate_tree'] and i['lock_sha256']==pins['source_hashes']['Cargo.lock']
    assert b['commit']==i['candidate_commit'] and b['tree']==i['candidate_tree'] and b['binary_sha256']==i['candidate_sha256'] and b['actual_root_compiled'] and b['fresh_target'] and b['exit']==0
    assert all(hash_ok(i[k]) for k in ('baseline_commit','baseline_tree','candidate_commit','candidate_tree','candidate_sha256','lock_sha256'))
    epath=out/'proofs/i32/evidence.json';opath=out/'proofs/i32/ordinary-evidence.json'
    assert c['proof_evidence_sha256']==sha(epath) and c['ordinary_evidence_sha256']==sha(opath)
    resource=read(out/'resource-summary.json');assert resource['failure'] is None and all(x['exit']==0 and x['guard'] is None for x in resource['steps'])
    names=[r['name'] for r in resource['steps']];assert names.count('candidate')==names.count('d-proof-i32')==names.count('d-ordinary-i32')==1
    assert names.index('candidate')<names.index('d-proof-i32')<names.index('d-ordinary-i32')
    assert 'reference' not in names and 'negative' not in names and not any(x.startswith('c-') or x in ('normalized-workloads','ordinary-fixture') for x in names)
    e=read(epath);o=read(opath);proof=c['proof_results'];ordinary=c['ordinary_cases'];raw=read(out/'proof-raw-identities.json')
    assert e['igata_binary_sha256']==i['candidate_sha256'] and set(e['operators'])==set(o['operators'])==set(proof)==set(ordinary)==set(OPS)
    lines=[emit('IDENTITY',{k:i[k] for k in ('baseline_commit','baseline_tree','candidate_commit','candidate_tree','candidate_sha256','lock_sha256','prior_run','prior_job','prior_diagnosis_run','prior_diagnosis_job')})]
    for op in OPS:
        x=proof[op];r=e['operators'][op];z=o['operators'][op];h=x['actual_helper']
        assert h==r.get('actual_i32_add_helper')==z.get('actual_i32_add_helper')
        if op=='add':assert h['helper_body_sha256']==pins['helper_body_sha256'] and h['actual_generation_required'] is True and hash_ok(h['helper_signature_sha256'])
        else:assert h is None
        for k in ('emitted_part_sha256','native_runtime_source_sha256','ordinary_manifest_sha256'):assert hash_ok(x[k]) and x[k]==r[k]==z[k]
        assert ordinary[op]==z['result_and_fuel_cases']==252 and z['exit']==0
        expect={'positive':None,'wrong_value':'fn leaf0','wrong_fuel':'fn f0'}
        if op=='add':expect['wrong_helper_width']='ensures result==i32_add'
        assert set(x['cases'])==set(r['results'])==set(expect)
        counts=[]
        for case,marker in expect.items():
            v=x['cases'][case];actual=r['results'][case]
            assert v['raw_log_sha256']==actual['log_sha256']
            for k in ('verified','errors','exit'):assert type(v[k]) is int and v[k]>=0 and v[k]==actual[k]
            assert actual['expected_bad_function']==marker
            if marker is None:assert v['exit']==v['errors']==0 and v['verified']>0
            else:assert v['exit']==v['errors']==1 and v['verified']==x['cases']['positive']['verified']-1
            for kind,key in (('rs','source_sha256'),('log','raw_log_sha256')):
                name=f'i32/{op}/proof/{op}_{case}.{kind}';w=raw[name]
                assert v[key]==w['original_sha256'] and w['artifact_sha256']==sha(out/'proofs'/name)
            counts.append([case,v['verified'],v['errors'],v['exit'],v['source_sha256'],v['raw_log_sha256']])
        lines.append(emit('OP',{'op':op,'proof_counts':counts,'ordinary_cases':252,'helper_body_sha256':h['helper_body_sha256'] if h else None,'emitted_part_sha256':x['emitted_part_sha256'],'native_runtime_source_sha256':x['native_runtime_source_sha256']}))
    lines.append(emit('ERASURE',projection))
    lines.append(emit('COMPLETE',{'status':'actual_i32_stage_complete_not_adopted','prior_original_experiment_failed':True,'ordinary_cases':1008,'proof_ops':4,'timed':False,'candidate_adopted':False,'proof_evidence_sha256':c['proof_evidence_sha256'],'ordinary_evidence_sha256':c['ordinary_evidence_sha256'],'completion_sha256':sha(out/'experiment-completion.json'),'artifact_manifest_sha256':sha(out/'artifact-manifest.json')}))
    return lines
def main():
    assert len(sys.argv)==3
    for x in reports(Path(sys.argv[1]),Path(sys.argv[2])):print(x,flush=True)
if __name__=='__main__':main()
