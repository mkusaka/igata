#!/usr/bin/env python3
"""Reprove an exact verified named bitcount artifact and export reusable metadata."""
from __future__ import annotations
import argparse,json,pathlib,shutil,subprocess,sys,tempfile,types
sys.dont_write_bytecode=True
from typed_bitcount_wasm import decode
from verify_bitcounts import make,FILES,HERE as BITCOUNT_HERE
from verify_typed_bitcount import bindings
from verify_typed_store import reused_source
from verify_control import RUNTIME_PREFIX,tick_tail
from verify_chain import digest
from verify_i64 import verify
from verify_compare_convert import resource_gate
from verify_typed_scalar import put
from consume_typed_bitcount_sidecar import ARTIFACTS,sha,require_hash,check_identity,consume

def main():
    p=argparse.ArgumentParser(description=__doc__)
    for k in ("artifact","source-proof","igata-bin","verus","output"):p.add_argument("--"+k,type=pathlib.Path,required=True)
    p.add_argument("--export-name",required=True);p.add_argument("--timeout",type=int,default=120);p.add_argument("--min-free-bytes",type=int,default=0);p.add_argument("--pause-file",type=pathlib.Path);a=p.parse_args()
    for k in ("artifact","source_proof","igata_bin","verus","output","pause_file"):
        if getattr(a,k) is not None:setattr(a,k,getattr(a,k).resolve())
    origin=a.artifact;out=a.output;out.mkdir(parents=True,exist_ok=False);receipt=origin/"evidence.json";e=json.loads(receipt.read_text())
    if e["status"]!="verified_named_typed_bitcount_artifact":raise RuntimeError("fully verified named bitcount artifact required")
    guest=origin/"guest";wasm=origin/"input.wasm";require_hash(wasm,e["input_sha256"]);require_hash(origin/"decoded.json",e["decoded_sha256"]);require_hash(a.igata_bin,e["compiler_sha256"])
    for n,h in e["ordinary_generated_hashes"].items():require_hash(guest/n,h)
    model,crate,artifacts,semantics,src_result,src_receipt=reused_source(a)
    if crate!="typed_control_spec" or (artifacts,semantics,src_result,src_receipt)!=(e["source_artifacts"],e["independent_semantics_sha256"],e["source_export"],e["reused_source_receipt_sha256"]):raise RuntimeError("verified bitcount source dependency identity differs")
    fns=decode(wasm.read_bytes());f=next((f for f in fns if f.export==a.export_name),None)
    if f is None:raise RuntimeError("bitcount selected export outside admitted artifact")
    row=e["functions"][f.index]
    if any(row[k]!=v for k,v in f.record().items()):raise RuntimeError("selected source function record differs")
    d,target,func,w=bindings((guest/"src/lib.rs").read_text(),(guest/"src/part0.rs").read_text(),fns)[f.index]
    if (target,func,w,digest(d[1].encode()))!=(row["dispatcher_index"],row["func_entry"],row["typed_wrapper_sha256"],row["actual_dispatch_sha256"]):raise RuntimeError("selected actual dispatcher mapping differs")
    r=e["dispatchers"][str(target)];results=r["results"];pos=results["positive"]
    if set(results)!={"positive","wrong_value","wrong_fuel"} or pos["exit"]!=0 or pos["errors"]!=0 or not pos["verified"] or any(results[n]["exit"]!=1 or results[n]["errors"]!=1 or results[n]["verified"]!=pos["verified"]-1 or not results[n]["expected_diagnostic"] for n in ("wrong_value","wrong_fuel")):raise RuntimeError("selected producer actual proof/negative gate incomplete")
    for n,h in r["candidates"].items():require_hash(origin/f"f{target}"/(n+".rs"),h);require_hash(origin/f"f{target}"/(n+".log"),results[n]["log_sha256"])
    whole,tail=tick_tail((guest/"src/runtime.rs").read_text())
    if (digest(whole.encode()),digest(tail.encode()))!=(e["native_tick_sha256"],e["native_tick_tail_sha256"]):raise RuntimeError("selected deterministic tick source changed")
    prefix=RUNTIME_PREFIX.replace("mod wasm_semantics;\nuse wasm_semantics::*;",f"extern crate {crate};\nuse {crate}::wasm_semantics::*;\nuse vstd::std_specs::bits::*;\nuse vstd::bits::nat_count_ones;")+"{\n"+tail+"\n}\n"
    helper=(BITCOUNT_HERE/"bitcount_bridge.rs.in").read_text();candidate=make(f.canonical_op,target,prefix,d,helper)
    if digest(helper.encode())!=e["bridge_helper_sha256"] or candidate.encode()!=(origin/f"f{target}/positive.rs").read_bytes():raise RuntimeError("actual positive producer overlay not reproduced")
    producer=out/"producer";producer.mkdir();source=producer/"bitcount_proof.rs";source.write_text(candidate);resource_gate(a,out,"export exact named bitcount proof")
    flags=["--crate-type","lib","--crate-name","igata_bitcount_proof","--num-threads","1","--no-cheating","--import",f"{crate}={model/(crate+'.vir')}","--extern",f"{crate}={model/('lib'+crate+'.rlib')}","--export","igata_bitcount_proof.vir","--compile","-o","libigata_bitcount_proof.rlib",source.name]
    exported=verify(a.verus,flags,producer,producer/"export.log",None,a.timeout)
    if exported["verified"]!=pos["verified"]:raise RuntimeError("producer reproof count differs")
    sidecar=out/"sidecar";sidecar.mkdir()
    for n in ARTIFACTS:
        src=producer/n if n.startswith(("igata_","libigata_")) else model/n;shutil.copyfile(src,sidecar/n)
    identity={"schema":"igata.typed_bitcount.sidecar.v1","function":f.record(),"dispatcher_index":target,"func_entry":func,"typed_wrapper_sha256":w,"actual_dispatch_sha256":digest(d[1].encode()),
        "input_sha256":e["input_sha256"],"decoded_sha256":e["decoded_sha256"],"compiler_sha256":e["compiler_sha256"],"independent_semantics_sha256":semantics,"proof_overlay_sha256":sha(source),"ordinary_generated_hashes":e["ordinary_generated_hashes"],"proof_artifacts":{n:sha(sidecar/n) for n in ARTIFACTS},"original_verified_receipt_sha256":sha(receipt)}
    put(sidecar/"identity.json",identity);pin=sha(sidecar/"identity.json");check_identity(sidecar,pin,guest,wasm)
    # Short-lived copies only. The genuine source, guest, original proof, and
    # sidecar are never modified by identity-negative controls.
    rejected=[]
    with tempfile.TemporaryDirectory(dir=out,prefix="bitcount-sidecar-controls-") as t:
        t=pathlib.Path(t);copy_side=t/"sidecar";shutil.copytree(sidecar,copy_side)
        def refuse(name,fn):
            try:fn()
            except (RuntimeError,ValueError,KeyError,FileNotFoundError):rejected.append(name)
            else:raise RuntimeError("tampered bitcount identity accepted: "+name)
        changed={**identity,"dispatcher_index":len(fns)+1};put(copy_side/"identity.json",changed)
        refuse("manifest_pin",lambda:check_identity(copy_side,pin,guest,wasm))
        refuse("forged_dispatcher_identity_even_with_rehashed_manifest",lambda:check_identity(copy_side,sha(copy_side/"identity.json"),guest,wasm))
        shutil.copyfile(sidecar/"identity.json",copy_side/"identity.json")
        bad_wasm=t/"bad.wasm";bad_wasm.write_bytes(wasm.read_bytes()+b"\0");refuse("input_bytes",lambda:check_identity(sidecar,pin,guest,bad_wasm))
        bad_guest=t/"guest";shutil.copytree(guest,bad_guest);part=bad_guest/"src/part0.rs";part.write_bytes(part.read_bytes()+b"\n");refuse("ordinary_generated_bytes",lambda:check_identity(sidecar,pin,bad_guest,wasm))
        vir=copy_side/ARTIFACTS[0];vir.write_bytes(vir.read_bytes()+b"\0");refuse("proof_artifact_bytes",lambda:check_identity(copy_side,pin,guest,wasm))
    resource_gate(a,out,"source-free named bitcount consumer")
    consumer=consume(types.SimpleNamespace(sidecar=sidecar,identity_sha256=pin,guest=guest,input_wasm=wasm,verus=a.verus,output=out/"consumer",timeout=a.timeout))
    check_identity(sidecar,pin,guest,wasm)
    put(out/"evidence.json",{"status":"verified_reusable_named_bitcount_sidecar","identity":identity,"identity_sha256":pin,"producer_reproof":exported,"consumer":consumer,"identity_negative_controls":rejected,"ordinary_guest_untouched":True,"consumer_producer_source_present":False,"native_Instance_invoke_refinement":"unproved"});print("VERIFIED source-free named bitcount sidecar",a.export_name,pin)
if __name__=="__main__":main()
