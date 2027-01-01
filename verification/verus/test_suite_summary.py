#!/usr/bin/env python3
"""Synthetic only: no compiler, solver, file access, or aggregate job."""
import contextlib
import io
import hashlib
import json
from suite_summary import (project,ARTIFACTS,HISTORICAL,HISTORICAL_SIDECARS,TEMPORAL,
                           LIVE_ORDINARY,REUSED_ORDINARY,NA_ORDINARY,MAX_FAILURES,MAX_FAILURE_CHUNKS,bounded_line,pack_failure_chunks,summary_lines,receipt_digest,emit,emit_file)
SHA='a'*64

def proof():
    return {'registered_suite_passed':True,
            'source':{'alpha.rs':{'status':'pass','exit':0,'verified':3,'errors':0},
                      'beta-negative.rs':{'status':'expected_rejection','exit':1,'verified':3,'errors':1}},
            'artifacts':{k:{'status':'pass','exit':0} for k in ARTIFACTS},
            'historical_executable_fragments':{k:{'status':'recorded_origin_pass'} for k in HISTORICAL},
            'recorded_historical_sidecars':{k:{'status':'recorded_receipt_pass'} for k in HISTORICAL_SIDECARS},
            **{k:{'status':'pass','exit':0} for k in TEMPORAL}}
def ordinary():
    return {'registered_suite_passed':True,
            'cases':{**{k:{'status':'pass','exit':0} for k in LIVE_ORDINARY},
                     **{k:{'status':'pass'} for k in REUSED_ORDINARY},
                     **{k:{'status':'not_applicable'} for k in NA_ORDINARY}}}
def main():
    if not __debug__:raise RuntimeError('synthetic_checks_require_assertions')
    ids=[('alpha.rs',False),('beta-negative.rs',True)]
    n=0
    def yes(receipt,suite,expected_ids=ids):
        nonlocal n
        r=project(receipt,suite,SHA,expected_ids)
        assert r['summary_status']=='diagnostic_projection_only'
        bounded_line('IGATA_VERUS_AGGREGATE_SUMMARY',{k:v for k,v in r.items() if k!='failures'})
        chunks,emitted=pack_failure_chunks(suite,r['failures'])
        assert emitted==r['failure_count'] and len(chunks)<=MAX_FAILURE_CHUNKS
        packed=[x for line in chunks for x in json.loads(line.split(' ',1)[1])['rows']]
        assert packed==r['failures']
        lines=summary_lines(r)
        header=json.loads(lines[0].split(' ',1)[1])
        assert header['failure_details_complete'] is True and header['failure_rows_omitted']==0 and header['failure_chunks']==len(chunks) and lines[1:]==chunks
        assert '/private/' not in json.dumps(r)
        n+=1
        return r
    def no(fn):
        nonlocal n
        try:fn()
        except (ValueError,TypeError,KeyError):
            n+=1
        else:raise AssertionError('adverse_summary_accepted')
    r=yes(proof(),'proof')
    assert r['registered_suite_passed'] is True and r['failure_count']==0
    p=proof()
    p['registered_suite_passed']=False
    p['historical_executable_fragments']['w03_span']={'status':'fail'}
    r=yes(p,'proof')
    assert r['failure_count']==1 and r['failures']==[{'group':'historical_executable_fragments','id':'w03_span','status':'fail','category':'historical_gate_failed'}]
    p=proof();p['registered_suite_passed']=False
    p['recorded_historical_sidecars']['w03_number']={'status':'fail'}
    r=yes(p,'proof')
    assert r['failure_count']==1 and r['failures'][0]['group']=='recorded_historical_sidecars'
    p=proof();p['registered_suite_passed']=False
    p['artifact_registration_error']={'missing':['/private/untrusted'],'unregistered':['/private/untrusted2']}
    r=yes(p,'proof')
    assert r['registration_error_groups']==1 and r['registration']['artifact_registration']['missing_count']==1
    p=proof();p['registered_suite_passed']=False
    p['source']['alpha.rs']={'status':'fail','exit':None,'reason':'/private/untrusted'}
    r=yes(p,'proof')
    assert r['failures'][0]['category']=='process_exit_unavailable' and r['failures'][0]['exit'] is None
    p=proof();p['registered_suite_passed']=False
    r=yes(p,'proof')
    assert r['failed_gate_reason_present_in_projection'] is False and r['registered_suite_passed'] is False
    o=ordinary();r=yes(o,'ordinary',())
    assert [x['registered_ids'] for x in r['groups']]==[22,5,8] and r['registered_suite_passed'] is True
    o=ordinary();o['registered_suite_passed']=False;o['cases'][REUSED_ORDINARY[0]]={'status':'blocked'}
    r=yes(o,'ordinary',())
    assert 'exit' not in r['failures'][0] and r['failures'][0]['group']=='ordinary_reused'
    p=proof();p['registered_suite_passed']=False
    more=[('x'+str(i).zfill(4)+'z'*119+'.rs',bool(i%2)) for i in range(512)]
    p['source']={k:{'status':'fail','exit':None,'verified':10**7,'errors':10**7} for k,_ in more}
    p['artifacts']={k:{'status':'fail','exit':0,'reason':'/private/unknown'} for k in ARTIFACTS}
    p['historical_executable_fragments']={k:{'status':'fail'} for k in HISTORICAL}
    p['recorded_historical_sidecars']={k:{'status':'fail'} for k in HISTORICAL_SIDECARS}
    for k in TEMPORAL:p[k]={'status':'fail','exit':0,'reason':'/private/unknown'}
    r=yes(p,'proof',more)
    assert r['failure_count']==MAX_FAILURES and len(r['failures'])==MAX_FAILURES and r['failure_rows_omitted']==0 and r['failure_details_complete'] is True
    p=proof();many=[(f'x{i}.rs',bool(i%2)) for i in range(240)]
    p['source']={k:{'status':'expected_rejection' if neg else 'pass','exit':1 if neg else 0,'verified':3,'errors':1 if neg else 0} for k,neg in many}
    r=yes(p,'proof',many)
    assert r['groups'][0]=={'group':'source','registered_ids':240,'status_counts':{'expected_rejection':120,'pass':120}} and r['failure_details_complete'] is True
    no(lambda:project(proof(),'proof',SHA,ids+ids[:1]))
    no(lambda:project(proof(),'proof',SHA,ids+[('missing.rs',False)]))
    no(lambda:project(proof(),'proof',SHA,ids+[('/private/x',False)]))
    no(lambda:project(proof(),'proof',SHA,[('alpha.rs',True),('beta-negative.rs',True)]))
    no(lambda:project(proof(),'proof',SHA,[('alpha.rs',False),('beta-negative.rs',1)]))
    p=proof();p['source']['alpha.rs']['status']='unexpected'
    no(lambda:project(p,'proof',SHA,ids))
    p=proof();p['source']['alpha.rs']['exit']=1
    no(lambda:project(p,'proof',SHA,ids))
    p=proof();p['source']['alpha.rs']['verified']=-1
    no(lambda:project(p,'proof',SHA,ids))
    p=proof();p['source']['alpha.rs']['errors']=True
    no(lambda:project(p,'proof',SHA,ids))
    p=proof();p['artifacts']['unknown']={'status':'pass'}
    no(lambda:project(p,'proof',SHA,ids))
    o=ordinary();o['cases'][REUSED_ORDINARY[0]]['exit']=0
    no(lambda:project(o,'ordinary',SHA))
    o=ordinary();del o['cases'][LIVE_ORDINARY[0]]
    no(lambda:project(o,'ordinary',SHA))
    o=ordinary();o['cases'][LIVE_ORDINARY[0]]['exit']=1
    no(lambda:project(o,'ordinary',SHA))
    p=proof();p['registered_suite_passed']=1
    no(lambda:project(p,'proof',SHA,ids))
    no(lambda:project(proof(),'proof','not-a-digest',ids))
    p=proof();p['artifact_registration_error']={'missing':'not-a-list'}
    no(lambda:project(p,'proof',SHA,ids))
    p=proof();p['artifacts'][ARTIFACTS[0]]={'status':'blocked','exit':0}
    no(lambda:project(p,'proof',SHA,ids))
    p=proof();del p['artifacts'][ARTIFACTS[0]]['exit']
    no(lambda:project(p,'proof',SHA,ids))
    p=proof();p['artifacts'][ARTIFACTS[0]]['exit']=1
    no(lambda:project(p,'proof',SHA,ids))
    p=proof();p['temporal_upstream']['exit']=None
    no(lambda:project(p,'proof',SHA,ids))
    p=proof();p['registered_suite_passed']=False;p['artifacts'][ARTIFACTS[0]]={'status':'fail','exit':0,'reason':'/private/unknown'}
    r=yes(p,'proof');assert r['failures'][0]['category']=='exit_zero_gate_failed'
    p=proof();p['registered_suite_passed']=False;p['source']['alpha.rs']={'status':'fail','exit':1,'reason':'/private/untrusted'}
    r=yes(p,'proof');assert r['failures'][0]['category']=='nonzero_process_exit'
    p=proof();raw=(json.dumps(p,indent=2)+'\n').encode()
    assert receipt_digest(p,raw)==hashlib.sha256(raw).hexdigest();n+=1
    no(lambda:receipt_digest(p,raw+b' '))
    no(lambda:bounded_line('IGATA_VERUS_AGGREGATE_SUMMARY',{'x':'x'*4096}))
    p=proof();p['registered_suite_passed']=False;p['historical_executable_fragments']['w03_span']={'status':'fail','reason':'/private/untrusted'}
    stream=io.StringIO()
    with contextlib.redirect_stdout(stream):emit(p,'proof',SHA,ids)
    lines=stream.getvalue().splitlines()
    assert len(lines)==2 and lines[0].startswith('IGATA_VERUS_AGGREGATE_SUMMARY ') and lines[1].startswith('IGATA_VERUS_AGGREGATE_FAILURES ')
    assert json.loads(lines[0].split(' ',1)[1])['registered_suite_passed'] is False and '/private/' not in stream.getvalue();n+=1
    stream=io.StringIO()
    with contextlib.redirect_stdout(stream):emit(proof(),'proof',SHA,ids+ids[:1])
    assert json.loads(stream.getvalue().split(' ',1)[1])=={'summary_status':'unavailable','suite':'proof'};n+=1
    class MemoryFile:
        def __init__(self,raw):self.raw=raw
        def open(self,mode):
            assert mode=='rb'
            return io.BytesIO(self.raw)
    p=proof();raw=(json.dumps(p,indent=2)+'\n').encode()
    stream=io.StringIO()
    with contextlib.redirect_stdout(stream):emit_file(p,'proof',MemoryFile(raw),ids)
    row=json.loads(stream.getvalue().split(' ',1)[1])
    assert row['receipt_file_bytes_sha256']==hashlib.sha256(raw).hexdigest() and row['registered_suite_passed'] is True;n+=1
    stream=io.StringIO()
    with contextlib.redirect_stdout(stream):emit_file(p,'proof',MemoryFile(raw+b' '),ids)
    assert json.loads(stream.getvalue().split(' ',1)[1])=={'summary_status':'unavailable','suite':'proof'};n+=1
    too_many=[('x'+str(i)+'.rs',False) for i in range(513)]
    p=proof();p['source']={k:{'status':'fail','exit':None} for k,_ in too_many}
    no(lambda:project(p,'proof',SHA,too_many))
    chunks,emitted=pack_failure_chunks('proof',[{'group':'source','id':'x'*4096}])
    assert chunks==[] and emitted==0;n+=1
    r=project(proof(),'proof',SHA,ids)
    r['failures']=[{'group':'source','id':'x'*4096}];r['failure_count']=1
    r['registered_suite_passed']=False
    lines=summary_lines(r);header=json.loads(lines[0].split(' ',1)[1])
    assert len(lines)==1 and header['summary_status']=='diagnostic_projection_incomplete' and header['failure_details_complete'] is False and header['failure_rows_omitted']==1 and header['registered_suite_passed'] is False;n+=1
    assert n==42
    print(json.dumps({'synthetic_controls':n,'accepted_actual_proofs':0,'actual_ordinary':0}))

if __name__=='__main__':main()
