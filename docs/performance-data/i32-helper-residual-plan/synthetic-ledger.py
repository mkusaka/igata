"""Synthetic full 8/6 postprocessing gate only; never launch actual compiler, solver or workflow."""
import copy,hashlib,json,os,subprocess,sys,tempfile
from pathlib import Path
from guard import put,sha
from prefix_ledger import NAMES,ORDINARY,STEPS,record_prefix,validate_prefixes
from run import strict_proof,strict_ordinary
ROOT=Path(__file__).resolve().parent
PLAN=json.loads((ROOT/'stage-plan.json').read_text())
PINS=json.loads((ROOT/'source-pins.json').read_text())
def reject(fn):
    try:fn()
    except (AssertionError,FileExistsError,KeyError,StopIteration,ValueError):return
    raise AssertionError('synthetic invalid gate accepted')
def main():
    expected='a'*64
    with tempfile.TemporaryDirectory(prefix='igata-residual-ledger-synthetic-',dir=os.environ.get('TMPDIR','/tmp')) as tmp:
        out=Path(tmp);proofs=out/'proofs';proofs.mkdir()
        rows=[]; raw={}; identity={'candidate_tree':PINS['candidate_tree'],'candidate_sha256':expected}
        put(out/'identity.json',identity)
        for item in PLAN['stages']:
            stage=item['name']; p=proofs/stage;p.mkdir()
            h={'helper_body_sha256':PINS['helper_body_sha256'],'actual_generation_required':True}
            e={'results':{'positive':{'verified':10,'errors':0,'exit':0},'wrong':{'verified':9,'errors':1,'exit':1}}}
            if stage=='downstream-chain':e['identifier']={'compiler_sha256':expected}
            else:e['compiler_sha256']=expected
            status={'typed-control':'verified_named_typed_control_artifact','countdown-failure':'verified_exact_countdown_failure_fuel_and_progress','countdown-failure-frame':'verified_exact_countdown_failure_frame','typed-scalar':'verified_named_typed_scalar_artifact'}
            if stage in status:e['status']=status[stage]
            if stage=='countdown':e['actual_i32_add_helper']=h
            if stage=='typed-control':e['functions']=[{'export':'RepeatUntilZero','actual_i32_add_helper':h},{'export':'Branch','actual_i32_add_helper':None}]
            put(p/'evidence.json',e)
            row=strict_proof(stage,proofs,identity,PINS);rows.append(row);record_prefix(out,stage,'proof',rows)
            raw[stage+'/evidence.json']={'original_sha256':sha(p/'evidence.json'),'artifact_sha256':sha(p/'evidence.json')}
            if item.get('ordinary'):
                o=item['ordinary'];oexp=o['expected_cases'];dest=p/'chain' if stage=='downstream-chain' else p
                dest.mkdir(exist_ok=True)
                ev={'exit':0,'total_cases':oexp} if type(oexp) is int else {'exit':0,'total_cases':3,'cases':{'exampleA':1,'exampleB':2}}
                put(dest/'ordinary-evidence.json',ev)
                row.update(strict_ordinary(stage,proofs,oexp));record_prefix(out,stage,'ordinary',rows)
                key=stage+('/chain' if stage=='downstream-chain' else '')+'/ordinary-evidence.json'
                raw[key]={'original_sha256':sha(dest/'ordinary-evidence.json'),'artifact_sha256':sha(dest/'ordinary-evidence.json')}
        ledger=validate_prefixes(out,rows);assert len(ledger)==14
        assert tuple(r['stage'] for r in rows)==NAMES and sum('ordinary_cases' in r for r in rows)==6
        # Real old exclusive-write defect reproduction, in disposable synthetic files only.
        put(out/'old-prefix.json',[]);reject(lambda:put(out/'old-prefix.json',rows))
        # Duplicate stage write, missing receipt, unexpected duplicate filename, wrong snapshot, tampered final row, wrong original gate.
        reject(lambda:record_prefix(out,'countdown','proof',[{k:v for k,v in rows[0].items() if not k.startswith('ordinary') and k!='original_ordinary_runner_exit'}]))
        first=out/next(iter(ledger));original=first.read_bytes()
        first.unlink();reject(lambda:validate_prefixes(out,rows));first.write_bytes(original)
        extra=out/'prefix-99-duplicate-proof.json';extra.write_bytes(original);reject(lambda:validate_prefixes(out,rows));extra.unlink()
        changed=json.loads(original);changed['rows'][0]['proof_evidence_sha256']='b'*64
        first.write_text(json.dumps(changed)+'\n');reject(lambda:validate_prefixes(out,rows));first.write_bytes(original)
        wrong=copy.deepcopy(rows);wrong[0]['ordinary_cases']+=1;reject(lambda:validate_prefixes(out,wrong))
        reject(lambda:strict_ordinary('countdown',proofs,274))
        wrongid={'candidate_sha256':'b'*64};reject(lambda:strict_proof('countdown',proofs,wrongid,PINS))
        assert validate_prefixes(out,rows)==ledger
        put(out/'proof-raw-identities.json',raw)
        put(out/'resource-summary.json',{'failure':False,'steps':[{'exit':0,'guard':None} for _ in STEPS]})
        completion={'status':'actual_residual_proof_ordinary_complete_not_adopted','proof_stages':8,'ordinary_stages':6,'rows':rows,'candidate_adopted':False,'timed':False,'identity_sha256':sha(out/'identity.json'),'prefix_receipts':ledger}
        put(out/'experiment-completion.json',completion)
        put(out/'artifact-manifest.json',{'files':{p.relative_to(out).as_posix():sha(p) for p in sorted(out.rglob('*')) if p.is_file()}})
        result=subprocess.run([sys.executable,'-B',str(ROOT/'success-report.py'),str(out)],check=True,text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE,env={**os.environ,'PYTHONDONTWRITEBYTECODE':'1'},timeout=10)
        lines=result.stdout.splitlines()
        assert len(lines)==9 and sum(s.startswith('IGATA_I32_RESIDUAL_STAGE ') for s in lines)==8 and lines[-1].startswith('IGATA_I32_RESIDUAL_COMPLETE ')
        assert all(len(s.encode())<=4096 for s in lines)
        print(json.dumps({'status':'synthetic_only_full_8_proof_6_ordinary_postprocess_PASS','prefix_receipts':14,'success_report_lines':9,'rejected_controls':['old_exclusive_write_collision','duplicate_stage','missing_receipt','unexpected_duplicate_file','wrong_snapshot','incorrect_final_row','wrong_ordinary_count','wrong_compiler_identity'],'actual_compiler_or_solver_or_workflow_executed':False,'synthetic_success_report_sha256':hashlib.sha256(result.stdout.encode()).hexdigest()},sort_keys=True))
if __name__=='__main__':main()
