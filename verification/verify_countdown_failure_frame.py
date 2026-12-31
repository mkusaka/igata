#!/usr/bin/env python3
"""Strengthen actual countdown failure proof to all four raw scratch slots."""
from __future__ import annotations
import argparse,json,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from verify_chain import digest,replace_once
from verify_i64 import verify
from verify_countdown_failure import strengthen,NEW
from verify_typed_control import actual_overlay,bindings
from typed_control_wasm import decode
from verify_control import tick_tail
from verify_typed_scalar import put
from verify_compare_convert import resource_gate

FRAME="""
pub open spec fn failure_exact_frame(entry:Seq<u64>,current:Seq<u64>,fuel:u64)->bool {
    if fuel<4u64 {current==entry} else {
        let n=entry[0] as u32;
        let done=available_iterations(n,fuel);
        let rest=fuel as int-4-12*done;
        current.len()==4
        && current[0]==if done==0 {entry[0]} else {(n as int-done) as u64}
        && current[1] as int==done
        && current[2]==if rest<3 {
            if done==0 {entry[2]} else {0u64}
        } else if done<n as int {0u64}
        else if rest==3 {1u64}
        else {done as u64}
        && current[3]==entry[3]
    }
}
"""
HEAD_ORIGINAL="        && x@[1] <= u32::MAX as u64\n"
HEAD_NEW=HEAD_ORIGINAL+"""        && (if x@[1]==0u64 {
            x@[0]==entry[0] && x@[2]==entry[2]
        } else {
            x@[0]==(x@[0] as u32) as u64 && x@[2]==0u64
        })
"""
EXIT18_ORIGINAL="        && rt.limits.fuel as int == fuel0 as int - 7 - 12 * initial as int\n"
EXIT18_NEW=EXIT18_ORIGINAL+"""        && x@[2]==1u64
        && (if initial==0u32 {x@[0]==entry[0]} else {x@[0]==0u64})
"""
EXIT19_ORIGINAL="        && rt.limits.fuel as int == fuel0 as int - 8 - 12 * initial as int\n"
EXIT19_NEW=EXIT19_ORIGINAL+"""        && (if initial==0u32 {x@[0]==entry[0]} else {x@[0]==0u64})
"""
INNER_ORIGINAL="    x@[1] <= u32::MAX as u64,\n"
INNER_NEW=INNER_ORIGINAL+"""    x@[2]==0u64,
    if batch_count==0 && batch_iter.index()==0 {x@[0]==entry[0]}
    else {x@[0]==(x@[0] as u32) as u64},
"""
PROGRESS="        assert(failure_progress(entry,x@,fuel0));"
EXACT=PROGRESS+"\n        assert(failure_exact_frame(entry,x@,fuel0));"
CONTRACT=NEW+"        && failure_exact_frame(entry,current,fuel)\n"

def annotate(base):
    candidate=replace_once(base,"pub open spec fn countdown_outcome(",FRAME+"pub open spec fn countdown_outcome(")
    pairs=[(NEW,CONTRACT),(HEAD_ORIGINAL,HEAD_NEW),(EXIT18_ORIGINAL,EXIT18_NEW),
           (EXIT19_ORIGINAL,EXIT19_NEW),(INNER_ORIGINAL,INNER_NEW)]
    for old,new in pairs:candidate=replace_once(candidate,old,new)
    if candidate.count(PROGRESS)!=4:raise RuntimeError("missing actual checkpoint proof sites")
    candidate=candidate.replace(PROGRESS,EXACT)
    erased=candidate.replace(EXACT,PROGRESS)
    for old,new in reversed(pairs):erased=replace_once(erased,new,old)
    erased=replace_once(erased,FRAME,"")
    if erased!=base:raise RuntimeError("exact-frame strengthening changed the already verified overlay")
    return candidate

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--artifact",type=pathlib.Path,required=True)
    p.add_argument("--failure-proof",type=pathlib.Path,required=True)
    p.add_argument("--export-name",required=True)
    p.add_argument("--verus",type=pathlib.Path,required=True);p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--min-free-bytes",type=int,default=0);p.add_argument("--pause-file",type=pathlib.Path);p.add_argument("--timeout",type=int,default=120)
    a=p.parse_args()
    for n in ("artifact","failure_proof","verus","output"):setattr(a,n,getattr(a,n).resolve())
    if a.pause_file is not None:a.pause_file=a.pause_file.resolve()
    out=a.output;out.mkdir(parents=True,exist_ok=False);origin=a.artifact
    e=json.loads((origin/"evidence.json").read_text())
    previous=json.loads((a.failure_proof/"evidence.json").read_text())
    if (e["status"]!="verified_named_typed_control_artifact" or previous["status"]!="verified_exact_countdown_failure_fuel_and_progress"
        or previous["results"]["positive"]["exit"]!=0 or previous["results"]["positive"]["errors"]!=0):
        raise RuntimeError("previous actual failure proof not complete")
    guest=origin/"guest";raw=(origin/"input.wasm").read_bytes()
    if digest(raw)!=e["input_sha256"] or previous["input_sha256"]!=e["input_sha256"] or previous["ordinary_generated_hashes"]!=e["ordinary_generated_hashes"]:
        raise RuntimeError("previous proof artifact identity differs")
    rows=decode(raw);f=next((f for f in rows if f.export==a.export_name and f.kind=="countdown"),None)
    if f is None:raise RuntimeError("countdown export unavailable")
    row=e["functions"][f.index]
    if row!=previous["selected_function"]:raise RuntimeError("selected proof function changed")
    if any(digest((guest/n).read_bytes())!=h for n,h in e["ordinary_generated_hashes"].items()):raise RuntimeError("actual ordinary artifact changed")
    disp,func,target=bindings((guest/"src/lib.rs").read_text(),(guest/"src/part0.rs").read_text(),rows)[f.index]
    if target!=row["dispatcher_index"] or func!=row["func_entry"] or digest(disp[1].encode())!=row["actual_dispatch_sha256"]:raise RuntimeError("actual selected binding changed")
    _,tail=tick_tail((guest/"src/runtime.rs").read_text())
    base=actual_overlay(f,target,*disp,tail)
    stronger=strengthen(base)
    if (stronger.encode()!=(a.failure_proof/"positive.rs").read_bytes() or digest(stronger.encode())!=previous["candidate_hashes"]["positive"]):
        raise RuntimeError("previous failure fuel/progress overlay changed")
    model=origin/"source-model"
    if any(digest((model/n).read_bytes())!=h for n,h in e["source_artifacts"].items()):raise RuntimeError("source export changed")
    positive=annotate(stronger)
    candidates={"positive":(positive,None),
        "wrong_exit_temporary":(replace_once(positive,"else if rest==3 {1u64}","else if rest==3 {2u64}"),"exit temporary"),
        "wrong_raw_argument":(replace_once(positive,"current[0]==if done==0 {entry[0]} else",
            "current[0]==if done==0 {entry[0] as u32 as u64} else"),"raw argument")}
    flags=["--crate-type","lib","--num-threads","1","--no-cheating","--import",f"typed_control_spec={model/'typed_control_spec.vir'}","--extern",
        f"typed_control_spec={model/'libtyped_control_spec.rlib'}"]
    results={}
    for name,(src,negative) in candidates.items():
        resource_gate(a,out,name);file=out/(name+".rs");file.write_text(src)
        if negative is None:results[name]=verify(a.verus,[*flags,file.name],out,file.with_suffix(".log"),None,a.timeout)
        else:
            q=subprocess.run([str(a.verus),*flags,file.name],cwd=out,timeout=a.timeout,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
            file.with_suffix(".log").write_text(q.stdout);print(q.stdout,end="")
            m=re.search(r"verification results:: (\d+) verified, (\d+) errors",q.stdout)
            diag=[x for x in re.findall(r"^error: (.+)$",q.stdout,re.M) if not x.startswith("aborting due to")]
            marker="assert(failure_exact_frame(entry,x@,fuel0));"
            if q.returncode!=1 or m is None or int(m.group(2))!=1 or set(diag)!={"assertion failed"} or not 1<=len(diag)<=2 or marker not in q.stdout or file.name not in q.stdout or int(m.group(1))!=results["positive"]["verified"]-1:
                raise RuntimeError("incorrect raw frame did not reject its expected proof obligation")
            results[name]={"exit":q.returncode,"verified":int(m.group(1)),"errors":int(m.group(2)),"diagnostics":diag,
                "expected_diagnostic":"assertion failed","marker":marker,"log_sha256":digest(q.stdout.encode())}
    if any(digest((guest/n).read_bytes())!=h for n,h in e["ordinary_generated_hashes"].items()):raise RuntimeError("actual ordinary output changed")
    put(out/"evidence.json",{"status":"verified_exact_countdown_failure_frame","scope":"all four raw scratch slots at actual countdown fuel failure, exact progress/fuel and modeled store/high slots; native host runtime refinement unproved",
        "input_sha256":e["input_sha256"],"selected_function":row,"compiler_sha256":e["compiler_sha256"],
        "ordinary_generated_hashes":e["ordinary_generated_hashes"],"source_artifacts":e["source_artifacts"],
        "prior_failure_overlay_sha256":digest(stronger.encode()),
        "candidate_hashes":{n:digest((out/(n+".rs")).read_bytes()) for n in candidates},"results":results})
if __name__=="__main__":main()
