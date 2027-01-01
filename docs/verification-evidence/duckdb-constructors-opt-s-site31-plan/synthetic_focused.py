#!/usr/bin/env python3
"""Synthetic exact overlay and old-marker/Result binding controls only."""
import copy,json,sys
from pathlib import Path
import site31_overlay as overlay, site31_return_gate as ret, site31_budget as budget
from site31_return_gate import site31_gate as gate
def main(source):
    if not __debug__:raise RuntimeError('synthetic_checks_require_assertions')
    raw=(source/'scripts/workloads/duckdb-constructors.rs').read_bytes()
    out,sites,identity=overlay.render(raw)
    assert overlay.sha(out)==overlay.NEW and len(sites)==33 and identity['erasure_to_old_exact'] is True and identity['old_erasure_to_original_exact'] is True
    controls=1
    p={'test_binary_sha256':'a'*64,'test_binary_bytes':1234,'actual_cargo_profile_receipt_sha256':'b'*64}
    obs={'accepted':False,'profile':'official','receipt_identities':{'profile_receipt_sha256':'b'*64},
         'facts':{'build_verified':True,'binary_identity':'verified','format_verified':True,'launch_attempted':True,'guard':'none','binary_sha256':'a'*64,'binary_bytes':1234,'child_exit':101},
         'oracle':{'summary':['FAILED',6,1,0,0,0]}}
    old={'status':'original_oracle_failure_localized','original_oracle_accepted':False,
         'diagnostic':{'site_counts':[0]*30+[1,0,0],'marker_status':'first_failure','marker_sha256':'c'*64,
                     'failure':{'site':31,'site_name':'constructors_invoke','original_line':115,'phase':'constructors','occurrence':1,'count_actual':None,'count_expected':None,'sum_actual':None,'sum_expected':None}}}
    enter=gate.line(gate.record('entered'))
    def returned(event,count=None,variant=None):return enter+gate.line(gate.record(event,count,variant))
    def check(marker,status,boundary=False,focused=False,loc=old,observation=obs,pre=p):
        nonlocal controls
        r=ret.qualify(marker,loc,observation,pre)
        assert r['status']==status and r['boundary_return_observed'] is boundary and r['focused_failure_discriminant_observed'] is focused and r['internal_cause_known'] is False
        assert not boundary or r['return_event'] in ('returned_ok','returned_err')
        assert boundary or (r['return_count'] is None and r['return_variant'] is None)
        controls+=1
        return r
    check(returned('returned_ok',2),'site31_returned_ok_nonempty',True,True)
    check(returned('returned_err',None,'UninitializedElement'),'site31_returned_err',True,True)
    check(enter,'site31_return_not_observed');check(b'','site31_return_not_observed')
    check(returned('returned_ok',0),'return_binding_inconsistent')
    success=copy.deepcopy(obs);success['accepted']=True;success['facts']['child_exit']=0;success['oracle']['summary']=['ok',7,0,0,0,0]
    done=copy.deepcopy(old);done['status']='original_oracle_pass_and_complete_markers';done['original_oracle_accepted']=True;done['diagnostic']['marker_status']='complete'
    check(returned('returned_ok',0),'site31_returned_ok_empty',True,False,done,success)
    check(returned('returned_err',None,'Unreachable'),'return_binding_inconsistent',False,False,done,success)
    later=copy.deepcopy(old);later['diagnostic']['failure']['site']=32
    check(returned('returned_ok',0),'site31_returned_ok_empty',True,False,later,obs)
    earlier=copy.deepcopy(old);earlier['diagnostic']['failure']['site']=23;earlier['diagnostic']['site_counts'][30]=0
    check(b'','site31_not_reached',False,False,earlier,obs)
    check(returned('returned_ok',0),'return_binding_inconsistent',False,False,earlier,obs)
    check(returned('returned_err',None,'Unreachable'),'return_binding_unavailable',pre={**p,'test_binary_sha256':'d'*64})
    check(returned('returned_err',None,'Unreachable'),'return_binding_unavailable',pre={**p,'actual_cargo_profile_receipt_sha256':'d'*64})
    changed=copy.deepcopy(old);changed['diagnostic']['failure']['original_line']=116
    check(returned('returned_err',None,'Unreachable'),'return_binding_unavailable',loc=changed)
    changed=copy.deepcopy(old);changed['diagnostic']['site_counts'][30]=2
    check(returned('returned_err',None,'Unreachable'),'return_binding_unavailable',loc=changed)
    unqualified=copy.deepcopy(obs);unqualified['facts']['guard']='resource boundary'
    check(returned('returned_ok',2),'return_binding_unavailable',observation=unqualified)
    unqualified=copy.deepcopy(obs);unqualified['oracle']['summary']=['FAILED',5,1,0,0,0]
    check(returned('returned_err',None,'Unreachable'),'return_binding_unavailable',observation=unqualified)
    check(returned('returned_err',None,'Exit(42)'),'return_marker_invalid')
    check(enter+enter+enter,'return_marker_invalid')
    check(None,'return_marker_invalid')
    check(enter[:-1],'return_marker_invalid')
    check(returned('returned_err',None,'Unreachable'),'return_binding_unavailable',loc={})
    assert controls==22
    assert budget.remaining(10,10)==budget.WHOLE_INTERNAL
    assert budget.admit(7980,'official-build',7200)=={'remaining_seconds_floor':7980,'required_seconds':7980,'build_budget_seconds':7200,'execute_reserve_seconds':600,'report_reserve_seconds':180}
    budget.execute_admit(780)
    rejects=0
    for fn in (lambda:budget.admit(7979,'official-build',7200),lambda:budget.admit(7980,'official-build',7199),lambda:budget.admit(7981,'official-build',7201),lambda:budget.remaining(10,9),lambda:budget.execute_admit(779),lambda:budget.admit(9001,'official-build',7200),lambda:budget.admit(True,'official-build',7200),lambda:budget.admit(float('nan'),'official-build',7200)):
        try:fn()
        except ValueError:rejects+=1
        else:raise AssertionError('adverse_budget_accepted')
    assert rejects==8
    print('IGATA_DUCKDB_GIANT_SITE31_PREFLIGHT '+json.dumps({'controls':controls,'budget_accepts':3,'budget_refusals':8,'actual_native':0,'actual_giant':0,'source_only':True,'overlay_sha256':overlay.NEW,'helper_sha256':overlay.HELPER},separators=(',',':')),flush=True)
if __name__=='__main__':main(Path(sys.argv[1]).resolve())
