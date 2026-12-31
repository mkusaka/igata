#!/usr/bin/env python3
"""Synthetic receipt only: no Github, Verus, compiler, source patch, or actual rerun."""
import importlib.util,json,tempfile
from pathlib import Path
here=Path(__file__).resolve().parent
spec=importlib.util.spec_from_file_location('receipt',here/'failure-receipt.py');m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
with tempfile.TemporaryDirectory(dir='/tmp',prefix='i32-d-receipt-mock-') as d:
    p=Path(d);f=p/'add/proof';f.mkdir(parents=True)
    (f/'add_positive.rs').write_text('synthetic only')
    (f/'add_positive.log').write_text('error: postcondition not satisfied\n  fn leaf0\n  ensures binary_slots(old(x)@, final(x)@),\nverification results:: 182 verified, 1 errors\n')
    raw=b'File "/synthetic/private/path/verify_i32.py", line 243, in run\nFile "/synthetic/private/path/verify_chain.py", line 145, in verify\nverification results:: 182 verified, 1 errors\nRuntimeError: positive verification failed (exit 1)\n'
    result=m.diagnose(raw,p,1);a=json.loads(result)
    assert a['classification']=='positive_proof_failure' and a['frames']==[['verify_i32.py',243,'run'],['verify_chain.py',145,'verify']]
    assert a['case_receipts'][0]['solver_report_counts']==[[182,1]] and 'private/path' not in result
    assert a['last_observed_case_diagnostic_summary']['allowlisted_diagnostic_anchors']==['binary_slots','leaf0'] and a['last_observed_case_diagnostic_summary']['diagnostic_class_counts']['postcondition']==1
    assert a['proof_stage_completed'] is False and a['candidate_adopted'] is False
    unknown=m.diagnose(b'RuntimeError: secret synthetic text /private/path\n',p,1);assert json.loads(unknown)['classification']=='unknown' and 'secret synthetic text' not in unknown
    for op in m.OPS:
        f=p/op/'proof';f.mkdir(parents=True,exist_ok=True)
        for case in m.CASES:
            if op!='add' and case=='wrong_helper_width':continue
            (f/f'{op}_{case}.rs').write_text('synthetic')
            (f/f'{op}_{case}.log').write_text('verification results:: 182 verified, 1 errors\n')
    complete=m.diagnose(raw,p,1);assert len(('IGATA_I32_D_FAILURE '+complete).encode())<=4096 and len(json.loads(complete)['case_receipts'])==13
    try:m.diagnose(raw,p,0)
    except AssertionError:pass
    else:raise RuntimeError('successful exit must not emit failure receipt')
    print(json.dumps({'synthetic_only':True,'positive_failure_classified':True,'unknown_secret_text_excluded':True,'allowlisted_diagnostic_anchors_only':True,'all_13_case_metadata_retained':True,'success_exit_rejected':True,'compact_bytes':len(('IGATA_I32_D_FAILURE '+complete).encode()),'actual_compiler_solver_executed':False},sort_keys=True))
