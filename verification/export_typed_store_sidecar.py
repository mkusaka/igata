#!/usr/bin/env python3
"""Reprove one exact verified actual stateful artifact and export reusable proof metadata."""
from __future__ import annotations
import argparse,json,pathlib,shutil,sys,tempfile,types
sys.dont_write_bytecode=True
from typed_store_wasm import decode
from verify_typed_store import bindings,overlays,reused_source,candidate_bodies
from verify_control import tick_tail
from verify_i64 import verify
from verify_compare_convert import resource_gate
from verify_chain import digest
from verify_typed_scalar import put
from consume_typed_store_sidecar import ARTIFACTS,FILES,sha,require_hash,check_identity,consume

def main():
    p=argparse.ArgumentParser(description=__doc__)
    for n in ("artifact","source-proof","igata-bin","verus","output"):p.add_argument("--"+n,type=pathlib.Path,required=True)
    p.add_argument("--export-name",required=True);p.add_argument("--timeout",type=int,default=120);p.add_argument("--min-free-bytes",type=int,default=0);p.add_argument("--pause-file",type=pathlib.Path);a=p.parse_args()
    for n in ("artifact","source_proof","igata_bin","verus","output","pause_file"):
        if getattr(a,n) is not None:setattr(a,n,getattr(a,n).resolve())
    origin=a.artifact;out=a.output;out.mkdir(parents=True,exist_ok=False);receipt=origin/"evidence.json";e=json.loads(receipt.read_text())
    if e["status"]!="verified_named_typed_store_artifact":raise RuntimeError("fully verified named stateful artifact required")
    guest=origin/"guest";wasm=origin/"input.wasm";require_hash(wasm,e["input_sha256"]);require_hash(origin/"decoded.json",e["decoded_sha256"]);require_hash(a.igata_bin,e["compiler_sha256"])
    if set(e["ordinary_generated_hashes"])!=set(FILES):raise RuntimeError("stateful generated file inventory differs")
    for n,h in e["ordinary_generated_hashes"].items():require_hash(guest/n,h)
    model,crate,arts,semantics,source_result,source_receipt=reused_source(a)
    if crate!="typed_control_spec" or (arts,semantics,source_result,source_receipt)!=(e["source_artifacts"],e["independent_semantics_sha256"],e["source_export"],e["reused_verified_source_receipt_sha256"]):raise RuntimeError("verified source proof identity differs")
    module=decode(wasm.read_bytes())
    if module.record()!=e["module"]:raise RuntimeError("independent decoded stateful module differs")
    f=next((f for f in module.functions if f.export==a.export_name),None)
    if f is None:raise RuntimeError("selected function outside admitted stateful module")
    row=e["functions"][f.index]
    if any(row[k]!=v for k,v in f.record().items()):raise RuntimeError("selected stateful source function differs")
    part,lib,runtime=[(guest/n).read_text() for n in ("src/part0.rs","src/lib.rs","src/runtime.rs")]
    d,entry,target,w=bindings(lib,part,module)[f.index]
    if (target,entry,w,digest(d[1].encode()))!=(row["dispatcher_index"],row["func_entry"],row["typed_export_wrapper_sha256"],row["actual_dispatch_sha256"]):raise RuntimeError("selected actual stateful dispatcher differs")
    selected=e["dispatchers"][str(target)];rs=selected["results"];pos=rs["positive"];want=set(candidate_bodies(f.kind,d[1]))
    if set(rs)!=want or set(selected["candidates"])!=want or pos["exit"]!=0 or pos["errors"]!=0 or not pos["verified"] or any(rs[n]["exit"]!=1 or rs[n]["errors"]!=1 or rs[n]["verified"]!=pos["verified"]-1 or not rs[n]["expected_diagnostic"] for n in want-{"positive"}):raise RuntimeError("selected stateful producer proof/negative gate incomplete")
    for n,h in selected["candidates"].items():
        require_hash(origin/f"f{target}"/(n+".rs"),h);require_hash(origin/f"f{target}"/(n+".log"),rs[n]["log_sha256"])
    whole,tail=tick_tail(runtime)
    if (digest(whole.encode()),digest(tail.encode()))!=(e["native_tick_sha256"],e["native_tick_tail_sha256"]):raise RuntimeError("selected deterministic tick source differs")
    candidate,helpers=overlays(f.kind,target,d[0],d[1],runtime,tail,crate)
    if helpers!=selected["native_helper_hashes"] or candidate.encode()!=(origin/f"f{target}/positive.rs").read_bytes():raise RuntimeError("exact stateful producer overlay differs")
    producer=out/"producer";producer.mkdir();source=producer/"store_proof.rs";source.write_text(candidate);resource_gate(a,out,"export exact stateful proof")
    flags=["--crate-type","lib","--crate-name","igata_store_proof","--num-threads","1","--no-cheating","--import",f"{crate}={model/(crate+'.vir')}","--extern",f"{crate}={model/('lib'+crate+'.rlib')}","--export","igata_store_proof.vir","--compile","-o","libigata_store_proof.rlib",source.name]
    exported=verify(a.verus,flags,producer,producer/"export.log",None,a.timeout)
    if exported["verified"]!=pos["verified"]:raise RuntimeError("stateful producer reproof count differs")
    sidecar=out/"sidecar";sidecar.mkdir()
    for n in ARTIFACTS:shutil.copyfile((producer if n.startswith(("igata_","libigata_")) else model)/n,sidecar/n)
    identity={"schema":"igata.typed_store.sidecar.v1","function":f.record(),"module":module.record(),"dispatcher_index":target,"func_entry":entry,"typed_export_wrapper_sha256":w,"actual_dispatch_sha256":digest(d[1].encode()),"input_sha256":e["input_sha256"],"decoded_sha256":e["decoded_sha256"],"compiler_sha256":e["compiler_sha256"],"independent_semantics_sha256":semantics,"proof_overlay_sha256":sha(source),"ordinary_generated_hashes":e["ordinary_generated_hashes"],"proof_artifacts":{n:sha(sidecar/n) for n in ARTIFACTS},"original_verified_receipt_sha256":sha(receipt)}
    put(sidecar/"identity.json",identity);pin=sha(sidecar/"identity.json");check_identity(sidecar,pin,guest,wasm)
    # Each negative operates on isolated copies only; no original input or proof is modified.
    rejected=[]
    with tempfile.TemporaryDirectory(dir=out,prefix="stateful-sidecar-controls-") as t:
        t=pathlib.Path(t);copy_side=t/"sidecar";shutil.copytree(sidecar,copy_side)
        def refuse(name,fn,expected):
            try:fn()
            except (RuntimeError,ValueError,KeyError,FileNotFoundError) as ex:
                if str(ex)!=expected:raise RuntimeError("identity negative rejected for unexpected reason: "+name) from ex
                rejected.append(name)
            else:raise RuntimeError("tampered stateful identity accepted: "+name)
        changed={**identity,"dispatcher_index":len(module.functions)+1};put(copy_side/"identity.json",changed)
        refuse("manifest_pin",lambda:check_identity(copy_side,pin,guest,wasm),"stateful sidecar identity mismatch: identity.json")
        refuse("forged_dispatcher_identity_even_with_rehashed_manifest",lambda:check_identity(copy_side,sha(copy_side/"identity.json"),guest,wasm),"selected actual stateful dispatcher identity differs")
        shutil.copyfile(sidecar/"identity.json",copy_side/"identity.json")
        bad_wasm=t/"bad.wasm";bad_wasm.write_bytes(wasm.read_bytes()+b"\0");refuse("input_bytes",lambda:check_identity(sidecar,pin,guest,bad_wasm),"stateful sidecar identity mismatch: bad.wasm")
        bad_guest=t/"guest";(bad_guest/"src").mkdir(parents=True)
        for n in FILES:shutil.copyfile(guest/n,bad_guest/n)
        part=bad_guest/"src/part0.rs";part.write_bytes(part.read_bytes()+b"\n");refuse("ordinary_generated_bytes",lambda:check_identity(sidecar,pin,bad_guest,wasm),"stateful sidecar identity mismatch: part0.rs")
        vir=copy_side/ARTIFACTS[0];vir.write_bytes(vir.read_bytes()+b"\0");refuse("proof_artifact_bytes",lambda:check_identity(copy_side,pin,guest,wasm),"stateful sidecar identity mismatch: "+ARTIFACTS[0])
    resource_gate(a,out,"source-free named stateful consumer")
    consumer=consume(types.SimpleNamespace(sidecar=sidecar,identity_sha256=pin,guest=guest,input_wasm=wasm,verus=a.verus,output=out/"consumer",timeout=a.timeout))
    check_identity(sidecar,pin,guest,wasm)
    put(out/"evidence.json",{"status":"verified_reusable_named_stateful_sidecar","identity":identity,"identity_sha256":pin,"producer_reproof":exported,"consumer":consumer,"identity_negative_controls":rejected,"ordinary_guest_untouched":True,"consumer_producer_source_present":False,"native_Instance_invoke_refinement":"unproved"});print("VERIFIED source-free named stateful sidecar",a.export_name,pin)
if __name__=="__main__":main()
