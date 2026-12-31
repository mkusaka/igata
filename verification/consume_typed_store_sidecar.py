#!/usr/bin/env python3
"""Import identity-pinned stateful proof metadata without producer source."""
from __future__ import annotations
import argparse,json,pathlib,shutil,subprocess,sys
sys.dont_write_bytecode=True
from verify_chain import digest,replace_once
from verify_downstream_chain import result
from typed_store_wasm import decode
from verify_typed_store import bindings
from verify_typed_scalar import put
HERE=pathlib.Path(__file__).resolve().parent
ARTIFACTS=("igata_store_proof.vir","libigata_store_proof.rlib","typed_control_spec.vir","libtyped_control_spec.rlib")
FILES=("src/part0.rs","src/runtime.rs","src/lib.rs","Cargo.toml")

def sha(p):return digest(p.read_bytes())
def require_hash(p,h):
    if not p.is_file() or p.is_symlink() or sha(p)!=h:raise RuntimeError("stateful sidecar identity mismatch: "+p.name)
def check_identity(sidecar,pin,guest,wasm):
    require_hash(sidecar/"identity.json",pin);e=json.loads((sidecar/"identity.json").read_text())
    if e.get("schema")!="igata.typed_store.sidecar.v1" or set(e["proof_artifacts"])!=set(ARTIFACTS) or set(e["ordinary_generated_hashes"])!=set(FILES):raise RuntimeError("unexpected stateful sidecar inventory")
    require_hash(wasm,e["input_sha256"])
    for n,h in e["ordinary_generated_hashes"].items():require_hash(guest/n,h)
    for n,h in e["proof_artifacts"].items():require_hash(sidecar/n,h)
    module=decode(wasm.read_bytes());index=e["function"]["index"]
    if type(index) is not int or not 0<=index<len(module.functions) or module.functions[index].record()!=e["function"] or module.record()!=e["module"]:raise RuntimeError("selected stateful source identity differs")
    d,entry,target,w=bindings((guest/"src/lib.rs").read_text(),(guest/"src/part0.rs").read_text(),module)[index]
    if (target,entry,w,digest(d[1].encode()))!=(e["dispatcher_index"],e["func_entry"],e["typed_export_wrapper_sha256"],e["actual_dispatch_sha256"]):raise RuntimeError("selected actual stateful dispatcher identity differs")
    return e

def cases(kind):
    if kind=="global_roundtrip":
        base=(HERE/"typed_store_sidecar_global.rs.in").read_text()
        changes={
            "wrong_write":("final(rt).globals@ == old(rt).globals@.update(0,old(x)@[0])","final(rt).globals@ == old(rt).globals@.update(0,old(x)@[0]^1u64)"),
            "wrong_fuel":("final(rt).limits.fuel == old(rt).limits.fuel-8","final(rt).limits.fuel == old(rt).limits.fuel-7"),
            "wrong_frame":("final(hi)@ == old(hi)@","final(hi)@.len() == old(hi)@.len()+1"),
        }
    elif kind=="memory_roundtrip":
        base=(HERE/"typed_store_sidecar_memory.rs.in").read_text()
        changes={
            "wrong_write":("store_le_i32(old(rt).memory@,old(x)@[0] as nat,raw_slot_i32(old(x)@[1])).unwrap()","store_le_i32(old(rt).memory@,old(x)@[0] as nat,raw_slot_i32(old(x)@[1])^1u32).unwrap()"),
            "wrong_fuel":("final(rt).limits.fuel == old(rt).limits.fuel-6","final(rt).limits.fuel == old(rt).limits.fuel-5"),
            "wrong_frame":("final(hi)@ == old(hi)@","final(hi)@.len() == old(hi)@.len()+1"),
        }
    else:raise RuntimeError("unsupported stateful proof kind")
    return {"positive":(base,None),**{n:(replace_once(base,old,new),("postcondition not satisfied",new)) for n,(old,new) in changes.items()}}

def consume(a):
    e=check_identity(a.sidecar,a.identity_sha256,a.guest,a.input_wasm);out=a.output;out.mkdir(parents=True,exist_ok=False)
    for n in (*ARTIFACTS,"identity.json"):shutil.copyfile(a.sidecar/n,out/n)
    variants=cases(e["function"]["kind"]);rs={}
    flags=["--crate-type","lib","--num-threads","1","--no-cheating","-L","dependency=.","--import","typed_control_spec=typed_control_spec.vir","--extern","typed_control_spec=libtyped_control_spec.rlib","--import","igata_store_proof=igata_store_proof.vir","--extern","igata_store_proof=libigata_store_proof.rlib"]
    for n,(src,expected) in variants.items():
        check_identity(out,a.identity_sha256,a.guest,a.input_wasm)
        file=out/(n+".rs");file.write_text(src)
        r=result(a.verus,[*flags,file.name],out,file.with_suffix(".log"),expected,a.timeout)
        if n!="positive" and r["verified"]!=rs["positive"]["verified"]-1:raise RuntimeError("stateful downstream negative proof count differs")
        rs[n]=r
    check_identity(out,a.identity_sha256,a.guest,a.input_wasm)
    allowed=set(ARTIFACTS)|{"identity.json"}|{n+s for n in variants for s in (".rs",".log")}
    if set(p.name for p in out.iterdir())!=allowed:raise RuntimeError("unexpected source/artifact in source-free stateful consumer")
    receipt={"status":"verified_source_free_typed_store_consumer","identity_sha256":a.identity_sha256,"selected_function":e["function"],"dispatcher_index":e["dispatcher_index"],"imported_proof_artifacts":list(ARTIFACTS),"results":rs,"consumer_sources":{n:sha(out/(n+".rs")) for n in variants},"ordinary_native_Instance_invoke_refinement":"unproved","verifier_version":subprocess.check_output([str(a.verus),"--version"],text=True).strip()}
    put(out/"evidence.json",receipt);return receipt

def main():
    p=argparse.ArgumentParser(description=__doc__)
    for n in ("sidecar","guest","input-wasm","verus","output"):p.add_argument("--"+n,type=pathlib.Path,required=True)
    p.add_argument("--identity-sha256",required=True);p.add_argument("--timeout",type=int,default=120);a=p.parse_args()
    for n in ("sidecar","guest","input_wasm","verus","output"):setattr(a,n,getattr(a,n).resolve())
    print(json.dumps(consume(a),indent=2))
if __name__=="__main__":main()
