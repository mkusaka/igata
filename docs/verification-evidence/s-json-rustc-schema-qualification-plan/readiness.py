"""Pure structural readiness for one new negative format observation. No proof acceptance."""
import copy,math,re
MAX_RAW=262144
MAX_FUNCS=256
MAX_NOTES=512
CHILD_CAP=90
FINAL_RESERVE=30
WHOLE_GUARD=17*60
EMPTY="e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
KEYS=frozenset(("kind","mode","status","proof_credit","negative_eligible","process",
    "out","err","root_shape","verus_shape","platform_shape","summary_shape","summary",
    "diag_counts","diags","func_details_shape","reason"))
DIAGS={"records":0,"top_records":0,"child_records":0,"spans":0,"top_errors":0,
       "unknown_fields":0,"geometry_mismatch":0,"scan_complete":True}
def equal(x,y):
    if type(x) is not type(y):return False
    if type(y) is dict:return set(x)==set(y) and all(equal(x[k],y[k]) for k in y)
    if type(y) is list:return len(x)==len(y) and all(equal(a,b) for a,b in zip(x,y))
    return x==y
def stream(x):
    return type(x) is list and len(x)==3 and type(x[0]) is int and 0<=x[0]<=MAX_RAW and \
        type(x[1]) is str and re.fullmatch("[0-9a-f]{64}",x[1]) is not None and x[2] is True
def bounded(x,maximum):
    return type(x) is int and 0<=x<=maximum
def check(capture,qualifier,exact_actual_binding):
    """A shape predicate only; caller must supply actual separately checked process/source/tool/guard binding."""
    if exact_actual_binding is not True or type(capture) is not dict or type(qualifier) is not dict:
        return False
    if set(capture)!={"launched","exit","signal","limit","stdout","stderr"}:
        return False
    c=capture;q=qualifier
    if not (c["launched"] is True and type(c["exit"]) is int and c["exit"]==0 and
            c["signal"] is None and c["limit"]=="none" and stream(c["stdout"]) and
            c["stdout"][0]>0 and equal(c["stderr"],[0,EMPTY,True])):
        return False
    fixed={"kind":"format_qualification_only","mode":"positive","status":"stopped","proof_credit":0,
        "negative_eligible":False,"process":[0,None,"none"],"out":c["stdout"],"err":c["stderr"],
        "root_shape":[[6,6,0,6],0],"verus_shape":[[4,4,4,4,6],0],"platform_shape":[[4,4],0],
        "summary_shape":[[3,3,2,2,2,2],0],"summary":[7,0,True,True,False,False],
        "diag_counts":DIAGS,"diags":[],"reason":"func_details_shape_observed_unqualified"}
    if set(q)!=KEYS or not all(equal(q[k],v) for k,v in fixed.items()):
        return False
    f=q["func_details_shape"]
    if type(f) is not dict or set(f)!={"entries","observed_entries","exact_value_shapes",
            "unknown_fields","note_counts","scan_complete"}:
        return False
    n=f["entries"];notes=f["note_counts"]
    # Source/tool-specific prior actual positive shape (not a proof-count identity).
    return (bounded(n,MAX_FUNCS) and equal(n,52) and equal(f["observed_entries"],n) and
            equal(f["exact_value_shapes"],n) and equal(f["unknown_fields"],0) and
            type(notes) is list and len(notes)==2 and bounded(notes[0],MAX_NOTES) and
            equal(notes,[0,0]) and f["scan_complete"] is True)
def admit_full_child_budget(remaining):
    return (type(remaining) in (int,float) and math.isfinite(remaining) and
            CHILD_CAP+FINAL_RESERVE<=remaining<=WHOLE_GUARD)
def synthetic_controls():
    # Structural mock metadata only. No process, solver, actual readiness or proof credit.
    c={"launched":True,"exit":0,"signal":None,"limit":"none",
       "stdout":[100,"a"*64,True],"stderr":[0,EMPTY,True]}
    q={"kind":"format_qualification_only","mode":"positive","status":"stopped","proof_credit":0,
       "negative_eligible":False,"process":[0,None,"none"],"out":list(c["stdout"]),"err":list(c["stderr"]),
       "root_shape":[[6,6,0,6],0],"verus_shape":[[4,4,4,4,6],0],"platform_shape":[[4,4],0],
       "summary_shape":[[3,3,2,2,2,2],0],"summary":[7,0,True,True,False,False],
       "diag_counts":copy.deepcopy(DIAGS),"diags":[],"reason":"func_details_shape_observed_unqualified",
       "func_details_shape":{"entries":52,"observed_entries":52,"exact_value_shapes":52,
                             "unknown_fields":0,"note_counts":[0,0],"scan_complete":True}}
    if not check(c,q,True):raise AssertionError("readiness_control_baseline")
    bad=[]
    for key,value in (("launched",False),("exit",True),("exit",1),("signal",9),("limit","guard"),
                      ("stdout",[100,"a"*64,False]),("stdout",[262145,"a"*64,True]),
                      ("stderr",[1,"a"*64,True]),("stderr",[0,EMPTY,False])):
        bad.append(({**c,key:value},q,True))
    for key,value in (("proof_credit",1),("negative_eligible",True),("status","pass"),("reason","full_schema_unqualified"),
                      ("root_shape",[[6,6,0,6],1]),("summary",[7,1,True,True,False,False]),
                      ("summary",[7,0,1,True,False,False]),("out",[100,"b"*64,True]),
                      ("diag_counts",{**DIAGS,"records":1}),("diags",[[]]),("unexpected_field",0)):
        bad.append((c,{**q,key:value},True))
    for key,value in (("entries",257),("observed_entries",1),("exact_value_shapes",1),("unknown_fields",1),
                      ("note_counts",[513,0]),("note_counts",[3,1]),("scan_complete",False),
                      ("entries",True),("note_counts",[3,False])):
        bad.append((c,{**q,"func_details_shape":{**q["func_details_shape"],key:value}},True))
    # Consistent smaller record inventory still differs from the preregistered prior shape.
    bad.append((c,{**q,"func_details_shape":{**q["func_details_shape"],"entries":51,
        "observed_entries":51,"exact_value_shapes":51}},True))
    bad.append((c,{**q,"func_details_shape":{**q["func_details_shape"],"note_counts":[1,0]}},True))
    bad.append((c,q,False))
    bad.append((c,q,1))
    refused=0
    for x,y,z in bad:
        if check(x,y,z):raise AssertionError("readiness_control_accepted_unqualified")
        refused+=1
    if refused!=33:raise AssertionError("readiness_control_inventory")
    yes=(120,WHOLE_GUARD);no=(119.999,-1,True,float("inf"),float("nan"),WHOLE_GUARD+1)
    if not all(admit_full_child_budget(v) for v in yes) or any(admit_full_child_budget(v) for v in no):
        raise AssertionError("child_budget_controls")
    return {"synthetic_structural_accepts":1,"synthetic_structural_refusals":refused,
            "synthetic_budget_accepts":len(yes),"synthetic_budget_refusals":len(no),
            "actual_schema_observation_ready":False,"proof_credit":0,"negative_eligible":False}
