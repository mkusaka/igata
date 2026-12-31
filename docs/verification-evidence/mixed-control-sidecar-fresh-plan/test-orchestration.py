"""Run only parse/guard controls; never launches compilers/Verus or touches a checkout."""
from copy import deepcopy
from pathlib import Path
import json
import sys
sys.dont_write_bytecode=True

def exercise(m):
    h=lambda x:m.digest(x.encode())
    t=h("fixture-guest");c=h("fixture-compiler");v=m.TOOL["verus"];s=h("fixture-side");o=h("ordinary")
    a={"schema":1,"status":"verified_two_fresh_source_free_control_exports","compiler":{"source_commit":m.BASE,"source_tree":m.TREE,"compiler_sha256":c,"verus_sha256":v},
       "ordinary_before_sha256":t,"ordinary_after_proofs_sha256":t,"identity":{},"controls":{},"stages":{}}
    b={"status":"verified_fresh_ordinary_with_two_control_sidecars","cases":{"Pick":55,"RepeatUntilZero":273},
       "ordinary_graph":["typed-control-consumer","igata-guest"],"normal_build_includes_proof_artifacts":False,"whole_native_binary_on_off_comparison":"not_performed",
       "whole_tree_sha256":t,"proof_receipt_sha256":s,"ordinary_receipt_sha256":o,"whole_files":7}
    for idx,(ex,crate,n) in enumerate([("Pick","igata_cfg_pick",5),("RepeatUntilZero","igata_cfg_repeat",7)]):
        artifacts={x:h(x) for x in (crate+".vir","lib"+crate+".rlib","typed_control_spec.vir","libtyped_control_spec.rlib")}
        a["identity"][ex]={"target":idx,"body_sha256":h(ex+"body"),"proof_source_sha256":h(ex+"activeoverlay"),"selected_input_body_sha256":h(ex+"input"),
                           "pin":h(ex+"pin"),"artifacts":artifacts,"lineage":({k:h(k) for k in ("origin",)} if ex=="Pick" else {k:h(k) for k in ("origin","failure","frame")})}
        labels=("opposite_pin","opposite_self_consistent","wrong_input","wrong_ordinary_bytes","source_in_bundle",
                "self_consistent_wrong_target","self_consistent_wrong_row","self_consistent_wrong_body","self_consistent_wrong_proof_source")
        a["controls"][ex]={"opposite_pin":"external_pin","opposite_self_consistent":"requested_export","wrong_input":"file_digest","wrong_ordinary_bytes":"whole_guest","source_in_bundle":"bundle_inventory","self_consistent_wrong_target":"artifact_tuple","self_consistent_wrong_row":"artifact_tuple","self_consistent_wrong_body":"artifact_tuple","self_consistent_wrong_proof_source":"artifact_tuple",**{"corrupt_"+x:"file_digest" for x in artifacts}}
        for kind in ("producer","positive","wrong_value","wrong_fuel","wrong_partial_frame"):
            neg=kind.startswith("wrong")
            a["stages"][ex+"/"+kind]={"exit":int(neg),"verified":1 if neg else (n if kind=="producer" else 2),"errors":int(neg),"source_sha256":h(kind+ex),
                                      "raw_sha256":h("raw"+kind+ex),"bytes":168,"timing_observations":0,"wrong_claim_line":{"wrong_value":11,"wrong_fuel":12,"wrong_partial_frame":19}[kind] if neg else None}
    def ck(x,y):return m.final_checks(x,y,t,c,v,s,o)
    assert {k:z["expected_failures"] for k,z in ck(a,b).items()}=={"Pick":3,"RepeatUntilZero":3}
    M=[]
    def setpath(which,path,val,why):
        def mutate(x,y):
            cur=(x,y)[which]
            for k in path[:-1]:cur=cur[k]
            cur[path[-1]]=val
        M.append((mutate,why))
    for key in ("source_commit","source_tree","compiler_sha256","verus_sha256"):setpath(0,["compiler",key],h("stale"),"sidecar_compiler")
    for key in ("ordinary_before_sha256","ordinary_after_proofs_sha256"):setpath(0,[key],h("drift"),"sidecar_tree")
    setpath(0,["status"],"prepared_not_verified","sidecar_status")
    setpath(0,["schema"],True,"sidecar_status")
    setpath(0,["identity","RepeatUntilZero","pin"],a["identity"]["Pick"]["pin"],"same_sidecar_pin")
    setpath(0,["identity","Pick","artifacts","typed_control_spec.vir"],h("drift"),"source_model_pin")
    setpath(0,["identity","Pick","artifacts","libigata_cfg_pick.rlib"],"BAD","proof_artifacts")
    setpath(0,["identity","Pick","selected_input_body_sha256"],"file URI","export_identity")
    setpath(0,["identity","Pick","untrusted_extra"],42,"export_identity")
    setpath(0,["controls","Pick","corrupt_extra"],"wrong","control_coverage")
    setpath(0,["controls","RepeatUntilZero","wrong_input"],False,"control_coverage")
    setpath(0,["identity","Pick","target"],1,"export_origin")
    setpath(0,["identity","RepeatUntilZero","lineage"],{"origin":h("origin")},"export_origin")
    setpath(0,["identity","Pick","lineage","origin"],"bad","export_origin")
    setpath(0,["controls","Pick","wrong_input"],"unexpected_reason","control_coverage")
    setpath(0,["stages","Pick/wrong_fuel","wrong_claim_line"],13,"unlocated_negative")
    setpath(0,["stages","Pick/positive","timing_observations"],"unknown","strict_row")
    setpath(1,["whole_files"],0,"ordinary_identity")
    for scope,name in [("Pick","producer"),("RepeatUntilZero","positive")]:
        setpath(0,["stages",scope+"/"+name,"verified"],0,"wrong_positive")
        setpath(0,["stages",scope+"/"+name,"wrong_claim_line"],7,"wrong_positive")
    for k,val,why in [("exit",124,"unlocated_negative"),("wrong_claim_line",0,"unlocated_negative"),("errors",True,"strict_row"),("bytes",0,"strict_row"),("raw_sha256","bad","strict_row")]:
        setpath(0,["stages","Pick/wrong_partial_frame",k],val,why)
    setpath(1,["status"],"not_verified","ordinary_status")
    setpath(1,["cases","Pick"],54,"ordinary_cases")
    setpath(1,["ordinary_graph"],["typed-control-consumer","igata-guest","vstd"],"ordinary_graph")
    setpath(1,["normal_build_includes_proof_artifacts"],True,"isolation_scope")
    setpath(1,["whole_native_binary_on_off_comparison"],"performed","isolation_scope")
    for k in ("whole_tree_sha256","proof_receipt_sha256","ordinary_receipt_sha256"):setpath(1,[k],h("missinglink"),"ordinary_identity")
    def rename(x,y):x["stages"]["Pick/bogus"]=x["stages"].pop("Pick/wrong_value")
    M.append((rename,"export_stages"))
    M.append((lambda x,y:x["stages"].pop("RepeatUntilZero/positive"),"sidecar_cases"))
    def rejected(fn,why):
        try:fn()
        except m.Refused as err:assert str(err)==why,(why,str(err))
        else:raise AssertionError("accepted "+why)
    for mutate,why in M:
        z,w=deepcopy(a),deepcopy(b);mutate(z,w);rejected(lambda:ck(z,w),why)
    G=m.G
    args=[5*G,10*G,4*G,True,43*60];m.pure_guard(*args)
    gs=[(0,5*G+1,"scratch_limit"),(1,10*G-1,"disk_floor"),(2,4*G-1,"ram_floor"),(3,False,"cgroup_event"),(4,43*60+1,"job_timeout")]
    for i,val,why in gs:
        new=args[:];new[i]=val;rejected(lambda:m.pure_guard(*new),why)
    # Exercise the actual guard observer against memory-backed observations only.
    import time,types
    from unittest.mock import patch
    class Volume:
        def __init__(self,dev):self.dev=dev
        def stat(self):return types.SimpleNamespace(st_dev=self.dev)
    vol=Volume(1)
    def observation(physical_size=0,free=11*G,used=100,ram=5*G,ev=(0,0,0,31,100),headroom=None,dev=1):
        guard=m.Guard.__new__(m.Guard)
        guard.s=vol;guard.volumes=(Volume(dev),);guard.fs_initial={1:100};guard.start=time.monotonic()
        guard.events=(0,0,0,31,100);guard.events_last=guard.events;guard.peak=0;guard.peak_growth=0;guard.disk=None;guard.ram=None
        with patch.object(m,'physical',lambda _:physical_size),patch.object(m.shutil,'disk_usage',lambda _:types.SimpleNamespace(free=free,used=used)),patch.object(m,'cgroup',lambda:(ev,headroom)),patch.object(Path,'read_text',lambda _:f'MemAvailable: {ram//1024} kB\n'):
            guard.check()
        return guard
    assert observation().events_last==(0,0,0,31,100)
    guards=[({'physical_size':5*G+1},'scratch_limit'),({'used':100+5*G+1},'scratch_limit'),({'free':10*G-1},'disk_floor'),
            ({'ram':4*G-1024},'ram_floor'),({'headroom':4*G-1},'ram_floor'),({'ev':(0,0,1,31,100)},'cgroup_event'),
            ({'ev':(1,0,0,31,100)},'cgroup_event'),({'ev':(0,1,0,31,100)},'cgroup_event'),({'ev':(0,0,0,31,101)},'cgroup_event'),
            ({'ev':(0,0,-1,31,100)},'cgroup_event'),({'dev':2},'volume_identity')]
    for kw,why in guards:rejected(lambda:observation(**kw),why)
    valid={k:0 for k in m.OOM_KEYS}
    with patch.object(m,'oom_observation',lambda:{**valid,'system_oom_kill':None}):
        rejected(m.cgroup,'oom_observation')
    class CounterText:
        def __init__(self,t):self.t=t
        def read_text(self):return self.t
    assert m.selected_counters(CounterText('oom 0\noom_kill 0\n'),('oom','oom_kill'))=={'oom':0,'oom_kill':0}
    refusals=0
    for text in ('oom 0\n','oom 0\noom 0\noom_kill 0\n','oom x\noom_kill 0\n'):
        try:m.selected_counters(CounterText(text),('oom','oom_kill'))
        except ValueError:refusals+=1
        else:raise AssertionError('accepted broken OOM counter')
    return {"mock_only":True,"whole_valid_cases":1,"receipt_refusals":len(M),"valid_resource_boundary":1,"resource_refusals":len(gs),"observer_resource_accepts":1,"observer_resource_refusals":len(guards)+1,"counter_parse_accepts":1,"counter_parse_refusals":refusals,"actual_compiler_solver_or_CI":False}

if __name__=="__main__":
    import importlib.util
    sp=importlib.util.spec_from_file_location("cfg_experiment",Path(__file__).with_name("run.py"))
    m=importlib.util.module_from_spec(sp);sp.loader.exec_module(m)
    print(json.dumps(exercise(m),sort_keys=True))
