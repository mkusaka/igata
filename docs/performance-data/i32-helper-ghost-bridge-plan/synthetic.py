#!/usr/bin/env python3
"""Synthetic wrapper receipt/control tests only. No real compile/solver."""
import json,tempfile
from pathlib import Path
from importlib.util import spec_from_file_location,module_from_spec
from guard import sha
from run import OPS,PRIOR_SHA,check_proof,check_ordinary,complete,read,require_projection
here=Path(__file__).resolve().parent
spec=spec_from_file_location('report',here/'success-report.py');report=module_from_spec(spec);spec.loader.exec_module(report)
def wr(p,x):p.parent.mkdir(parents=True,exist_ok=True);p.write_text(json.dumps(x,sort_keys=True)+'\n')
def manifest(out):
    p=out/'artifact-manifest.json'
    if p.exists():p.unlink()
    files={f.relative_to(out).as_posix():sha(f) for f in out.rglob('*') if f.is_file()}
    wr(p,{'files':files,'bytes_before_manifest':sum((out/n).stat().st_size for n in files)})
def reject(f,mutation,callback):
    data=f.read_bytes();x=json.loads(data);mutation(x);wr(f,x)
    try:callback()
    except (AssertionError,KeyError,ValueError):pass
    else:raise RuntimeError('expected negative synthetic gate failure')
    finally:f.write_bytes(data)
def main():
    pins=read(here/'source-pins.json')
    with tempfile.TemporaryDirectory(dir='/tmp',prefix='igata-i32-diagnosis-synthetic-') as tmp:
        out=Path(tmp);p=out/'proofs/i32'
        ident={'candidate_sha256':'a'*64,'candidate_commit':'b'*64,'candidate_tree':pins['candidate_tree'],'baseline_commit':pins['remote_baseline'],'baseline_tree':pins['baseline_tree'],'lock_sha256':pins['source_hashes']['Cargo.lock'],'candidate_adopted':False,'timed':False,'prior_run':53015466308,'prior_job':164155432078,'prior_diagnosis_run':53018371164,'prior_diagnosis_job':164165111581};wr(out/'identity.json',ident)
        wr(out/'candidate-build.json',{'binary_sha256':ident['candidate_sha256'],'commit':ident['candidate_commit'],'tree':ident['candidate_tree'],'actual_root_compiled':True,'fresh_target':True,'exit':0})
        proof={'igata_binary_sha256':ident['candidate_sha256'],'operators':{}};ordinary={'operators':{}};raw={}
        for op in OPS:
            helper={'helper_body_sha256':pins['helper_body_sha256'],'helper_signature_sha256':'1'*64,'actual_generation_required':True} if op=='add' else None
            e={'actual_i32_add_helper':helper,'emitted_part_sha256':'2'*64,'native_runtime_source_sha256':'3'*64,'ordinary_manifest_sha256':'4'*64}
            ordinary['operators'][op]={**e,'exit':0,'result_and_fuel_cases':252}
            expect={'positive':None,'wrong_value':'fn leaf0','wrong_fuel':'fn f0'}
            if op=='add':expect['wrong_helper_width']='ensures result==i32_add'
            result={}
            for name,marker in expect.items():
                f=p/op/'proof'/f'{op}_{name}.rs';f.parent.mkdir(parents=True,exist_ok=True);f.write_text('synthetic selected source only\n');l=f.with_suffix('.log');l.write_text('synthetic solver receipt only\n')
                for x in (f,l):
                    raw[x.relative_to(out/'proofs').as_posix()]={'original_sha256':sha(x),'artifact_sha256':sha(x),'bytes':x.stat().st_size,'path_redacted':False}
                result[name]={'verified':20 if marker is None else 19,'errors':0 if marker is None else 1,'exit':0 if marker is None else 1,'expected_bad_function':marker,'log_sha256':sha(l)}
            proof['operators'][op]={**e,'results':result}
        wr(p/'evidence.json',proof);wr(p/'ordinary-evidence.json',ordinary);wr(out/'proof-raw-identities.json',raw)
        steps=[{'name':n,'exit':0,'guard':None} for n in ('candidate','d-proof-i32','d-ordinary-i32')];wr(out/'resource-summary.json',{'failure':None,'steps':steps})
        pp=check_proof(p,ident,pins);oo=check_ordinary(p,pp)
        overlay={'fresh_actual_overlay_sha256':pp['add']['cases']['positive']['source_sha256'],'exact_ghost_prefix_count':1,'erased_projection_sha256':pins['prior_actual_add_positive_overlay_sha256'],'prior_observed_actual_overlay_sha256':pins['prior_actual_add_positive_overlay_sha256'],'erasure_matches_prior_observed_digest':True,'old_artifact_read':False,'old_projection_bytes_saved':False}
        # Constructed receipt only tests downstream gate wiring. Separate projection test validates actual inverse operation.
        wr(out/'actual-add-overlay-erasure.json',overlay);complete(out,ident,pins,steps,pp,oo);manifest(out)
        lines=report.reports(out,here);assert len(lines)==7 and all(len(x.encode())<=4096 for x in lines)
        rejects=0
        for mut in (lambda x:x.update(exact_ghost_prefix_count=2),lambda x:x.update(erasure_matches_prior_observed_digest=False),lambda x:x.update(erased_projection_sha256='5'*64),lambda x:x.update(fresh_actual_overlay_sha256='6'*64),lambda x:x.update(old_artifact_read=True)):
            reject(out/'actual-add-overlay-erasure.json',mut,lambda:require_projection(read(out/'actual-add-overlay-erasure.json'),pins,pp['add']['cases']['positive']['source_sha256']));rejects+=1
        for mut in (
            lambda x:x.update(igata_binary_sha256='9'*64),
            lambda x:x['operators']['add'].update(actual_i32_add_helper=None),
            lambda x:x['operators']['mul'].update(actual_i32_add_helper=x['operators']['add']['actual_i32_add_helper']),
            lambda x:x['operators']['add']['results'].pop('wrong_helper_width'),
            lambda x:x['operators']['add']['results']['wrong_helper_width'].update(errors=0),
            lambda x:x['operators']['add']['results']['wrong_helper_width'].update(expected_bad_function='fn leaf0'),
            lambda x:x['operators']['and']['results']['wrong_value'].update(log_sha256='8'*64),
        ):
            reject(p/'evidence.json',mut,lambda:check_proof(p,ident,pins));rejects+=1
        reject(p/'ordinary-evidence.json',lambda x:x['operators']['rotl'].update(result_and_fuel_cases=251),lambda:check_ordinary(p,pp));rejects+=1
        reject(p/'ordinary-evidence.json',lambda x:x['operators']['add'].update(native_runtime_source_sha256='f'*64),lambda:check_ordinary(p,pp));rejects+=1
        # Verify compact reporter's own failure-path checks even with a matching mock manifest.
        c=out/'experiment-completion.json';data=c.read_bytes()
        for mut in (lambda x:x.update(candidate_adopted=True),lambda x:x.update(total_ordinary_cases=1007),lambda x:x['proof_results']['add']['cases']['wrong_helper_width'].update(exit=0)):
            x=json.loads(data);mut(x);wr(c,x);manifest(out)
            try:report.reports(out,here)
            except (AssertionError,KeyError,ValueError):rejects+=1
            else:raise RuntimeError('report accepted tampered completion')
            finally:c.write_bytes(data);manifest(out)
        assert report.reports(out,here)==lines
        print(json.dumps({'synthetic_only':True,'actual_proof_schema_and_complete_report_tested':True,'compact_lines':len(lines),'max_line_bytes':max(len(x.encode()) for x in lines),'mutated_controls_rejected':rejects,'actual_compiler_or_solver_executed':False,'actual_proof_pass':False},sort_keys=True))
if __name__=='__main__':main()
