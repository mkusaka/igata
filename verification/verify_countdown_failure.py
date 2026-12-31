#!/usr/bin/env python3
"""Strengthen the actual countdown proof at every failing fuel checkpoint.

The sufficient-fuel contract was already proved. This cut derives exact
insufficient-fuel cost and completed progress from the admitted source
loop, and adds only erased proof checkpoints to the actual dispatcher.
"""
from __future__ import annotations
import argparse,json,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from verify_chain import digest,replace_once
from verify_i64 import verify
from verify_typed_control import actual_overlay,bindings
from typed_control_wasm import decode
from verify_control import tick_tail
from verify_typed_scalar import put
from verify_compare_convert import resource_gate

FAILURE_SPEC="""
pub open spec fn available_iterations(input:u32,fuel:u64)->int {
    if fuel<4u64 {0} else {
        let budget=(fuel as int-4)/12;
        if budget<input as int {budget} else {input as int}
    }
}
pub open spec fn failure_remaining(input:u32,fuel:u64)->int {
    if fuel<4u64 {fuel as int} else {
        let done=available_iterations(input,fuel);
        let rest=fuel as int-4-12*done;
        if rest<3 {rest} else if done<input as int {rest-3} else {0}
    }
}
pub open spec fn failure_progress(entry:Seq<u64>,current:Seq<u64>,fuel:u64)->bool {
    if fuel<4u64 {current==entry} else {
        let n=entry[0] as u32;
        let done=available_iterations(n,fuel);
        current.len()==4 && current[1] as int==done
        && (current[0] as u32) as int==n as int-done
        && current[3]==entry[3]
    }
}
proof fn lemma_progress_checkpoint(input:u32,fuel:u64,done:int,rest:int)
    requires fuel>=4u64, 0<=done<=input as int,
        0<=rest, fuel as int==4+12*done+rest,
        if done<input as int {rest<12} else {rest<5},
    ensures available_iterations(input,fuel)==done,
        failure_remaining(input,fuel)==
            if rest<3 {rest} else if done<input as int {rest-3} else {0},
{
    let avail=fuel as int-4;
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(avail,12);
    assert(avail==12*(avail/12)+avail%12);
    assert(0<=avail%12<12);
    assert(avail==12*done+rest);
    if done<input as int {
        assert(rest<12);
        if avail/12<done {
            assert(avail/12<=done-1);
            assert(avail<12*done);
            assert(false);
        }
        if avail/12>done {
            assert(avail/12>=done+1);
            assert(avail>=12*(done+1));
            assert(false);
        }
        assert(avail/12==done);
    } else {
        if avail/12<done {
            assert(avail/12<=done-1);
            assert(avail<12*done);
            assert(false);
        }
        assert(avail/12>=done);
    }
}
"""
# This proof checks the original frame invariants and invokes the
# independent arithmetic progress lemma only where a real tick can
# fail. These proof blocks are erased; no execution branch is inserted.
AT_HEAD="""
proof {
    if rt.limits.fuel<3u64 {
        lemma_progress_checkpoint(initial,fuel0,x@[1] as int,rt.limits.fuel as int);
        assert(failure_remaining(initial,fuel0)==rt.limits.fuel as int);
        assert(failure_progress(entry,x@,fuel0));
    }
}
"""
AT_BODY="""
proof {
    if rt.limits.fuel<9u64 {
        assert(x@[0] as u32!=0u32);
        lemma_progress_checkpoint(initial,fuel0,x@[1] as int,rt.limits.fuel as int+3);
        assert(failure_remaining(initial,fuel0)==rt.limits.fuel as int);
        assert(failure_progress(entry,x@,fuel0));
    }
}
"""
AT_EXIT_18="""
proof {
    if rt.limits.fuel<1u64 {
        lemma_progress_checkpoint(initial,fuel0,initial as int,rt.limits.fuel as int+3);
        assert(failure_remaining(initial,fuel0)==rt.limits.fuel as int);
        assert(failure_progress(entry,x@,fuel0));
    }
}
"""
AT_EXIT_19="""
proof {
    if rt.limits.fuel<1u64 {
        lemma_progress_checkpoint(initial,fuel0,initial as int,rt.limits.fuel as int+4);
        assert(failure_remaining(initial,fuel0)==rt.limits.fuel as int);
        assert(failure_progress(entry,x@,fuel0));
    }
}
"""
OLD="        && remaining < 9u64\n"
NEW=OLD+"        && remaining as int == failure_remaining(entry[0] as u32,fuel)\n        && failure_progress(entry,current,fuel)\n"
INSERTIONS=[("pub open spec fn countdown_outcome(",FAILURE_SPEC),
            ("rt.tick(3)?;x[2]=",AT_HEAD),("rt.tick(9)?;let extra=",AT_BODY),
            ("18=>{rt.tick(1)?;",AT_EXIT_18),("19=>{rt.tick(1)?;",AT_EXIT_19)]

def strengthen(base):
    candidate=replace_once(base,OLD,NEW)
    for marker,proof in INSERTIONS:
        if marker.startswith("18=>{") or marker.startswith("19=>{"):
            split=marker.index("{")+1
            candidate=replace_once(candidate,marker,marker[:split]+proof+marker[split:])
        else:candidate=replace_once(candidate,marker,proof+marker)
    erased=replace_once(candidate,NEW,OLD)
    for _,proof in INSERTIONS:erased=replace_once(erased,proof,"")
    if erased!=base:raise RuntimeError("strengthening changed previously verified executable/annotation content")
    return candidate

def run(a):
    artifact=a.artifact;out=a.output;out.mkdir(parents=True,exist_ok=False)
    e=json.loads((artifact/"evidence.json").read_text())
    if e["status"]!="verified_named_typed_control_artifact":raise RuntimeError("actual typed control artifact not verified")
    guest=artifact/"guest";raw=(artifact/"input.wasm").read_bytes()
    if digest(raw)!=e["input_sha256"]:raise RuntimeError("typed control input changed")
    rows=decode(raw);f=next((f for f in rows if f.export==a.export_name and f.kind=="countdown"),None)
    if f is None:raise RuntimeError("selected actual countdown absent")
    row=e["functions"][f.index]
    if any(row[k]!=v for k,v in f.record().items()):raise RuntimeError("selected source identity differs")
    for n,h in e["ordinary_generated_hashes"].items():
        if digest((guest/n).read_bytes())!=h:raise RuntimeError("ordinary guest identity changed")
    disp,func,target=bindings((guest/"src/lib.rs").read_text(),(guest/"src/part0.rs").read_text(),rows)[f.index]
    if (target!=row["dispatcher_index"] or func!=row["func_entry"] or digest(disp[1].encode())!=row["actual_dispatch_sha256"]):
        raise RuntimeError("countdown binding changed")
    _,tail=tick_tail((guest/"src/runtime.rs").read_text())
    base=actual_overlay(f,target,*disp,tail)
    original=(artifact/f"f{f.index}"/"positive.rs").read_bytes()
    if base.encode()!=original or digest(original)!=row["candidates"]["positive"]:raise RuntimeError("exact existing overlay changed")
    model=artifact/"source-model"
    for n,h in e["source_artifacts"].items():
        if digest((model/n).read_bytes())!=h:raise RuntimeError("source proof export changed")
    stronger=strengthen(base)
    # A false remaining-fuel postcondition is rejected by the exact
    # actual dispatcher; an independently false completed-iterations
    # claim is also rejected. No altered ordinary code is executed.
    claims={
       "positive":(stronger,None),
       "wrong_remaining":(replace_once(stronger,"remaining as int == failure_remaining(entry[0] as u32,fuel)",
              "remaining as int == failure_remaining(entry[0] as u32,fuel)+1"),"wrong_remaining"),
       "wrong_progress":(replace_once(stronger,"current[1] as int==done","current[1] as int==done+1"),"wrong_progress"),
    }
    flags=["--crate-type","lib","--num-threads","1","--no-cheating","--import",f"typed_control_spec={model/'typed_control_spec.vir'}",
        "--extern",f"typed_control_spec={model/'libtyped_control_spec.rlib'}"]
    results={}
    for name,(src,negative) in claims.items():
        resource_gate(a,out,name)
        file=out/(name+".rs");file.write_text(src)
        if negative is None:
            results[name]=verify(a.verus,[*flags,file.name],out,file.with_suffix(".log"),None,a.timeout)
        else:
            p=subprocess.run([str(a.verus),*flags,file.name],cwd=out,timeout=a.timeout,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
            file.with_suffix(".log").write_text(p.stdout);print(p.stdout,end="")
            m=re.search(r"verification results:: (\d+) verified, (\d+) errors",p.stdout)
            diagnostics=[x for x in re.findall(r"^error: (.+)$",p.stdout,re.M) if not x.startswith("aborting due to")]
            marker="countdown_outcome(old(x)@, final(x)@, old(rt).limits.fuel" if negative=="wrong_remaining" else "assert(failure_progress(entry,x@,fuel0));"
            wanted={"postcondition not satisfied"} if negative=="wrong_remaining" else {"assertion failed"}
            if p.returncode!=1 or not m or int(m.group(2))!=1 or set(diagnostics)!=wanted or not 1<=len(diagnostics)<=2 or marker not in p.stdout or file.name not in p.stdout:
                raise RuntimeError("incorrect countdown claim not rejected for expected exact obligation")
            if int(m.group(1))!=results["positive"]["verified"]-1:
                raise RuntimeError("wrong countdown proof function count")
            results[name]={"exit":p.returncode,"verified":int(m.group(1)),"errors":int(m.group(2)),"diagnostics":diagnostics,
                "marker":marker,"expected_diagnostic":sorted(wanted),"maximum_diagnostics":2,"log_sha256":digest(p.stdout.encode())}
    if any(digest((guest/n).read_bytes())!=h for n,h in e["ordinary_generated_hashes"].items()):
        raise RuntimeError("ordinary generated control artifact changed during proof")
    if any(digest((model/n).read_bytes())!=h for n,h in e["source_artifacts"].items()):
        raise RuntimeError("independent control proof export changed during proof")
    put(out/"evidence.json",{"status":"verified_exact_countdown_failure_fuel_and_progress",
        "scope":"selected actual countdown dispatcher; exact deterministic failed fuel and completed iterations, modeled store/high-slot frame; x2 partial scratch and native host refinement remain open",
        "input_sha256":e["input_sha256"],"compiler_sha256":e["compiler_sha256"],"selected_function":row,
        "ordinary_generated_hashes":e["ordinary_generated_hashes"],"source_artifacts":e["source_artifacts"],
        "source_model_sha256":e["independent_semantics_sha256"],"actual_existing_overlay_sha256":digest(original),
        "candidate_hashes":{n:digest((out/(n+".rs")).read_bytes()) for n in claims},"results":results})
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--artifact",type=pathlib.Path,required=True);p.add_argument("--export-name",required=True)
    p.add_argument("--verus",type=pathlib.Path,required=True);p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--min-free-bytes",type=int,default=0);p.add_argument("--pause-file",type=pathlib.Path);p.add_argument("--timeout",type=int,default=120)
    a=p.parse_args()
    for n in ("artifact","verus","output"):setattr(a,n,getattr(a,n).resolve())
    if a.pause_file is not None:a.pause_file=a.pause_file.resolve()
    run(a)
if __name__=="__main__":main()
