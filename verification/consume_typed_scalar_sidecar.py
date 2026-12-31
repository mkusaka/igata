#!/usr/bin/env python3
"""Verify a source-free downstream consumer of a pinned scalar proof sidecar."""
from __future__ import annotations
import argparse,json,pathlib,subprocess,sys
sys.dont_write_bytecode=True
from verify_chain import HERE,digest,replace_once
from verify_downstream_chain import result
from typed_scalar_wasm import decode
from verify_typed_scalar import checked_bindings,put

ARTIFACTS=("igata_scalar_proof.vir","libigata_scalar_proof.rlib",
           "wasm_semantics.vir","libwasm_semantics.rlib")
GUEST_FILES=("src/part0.rs","src/lib.rs","src/runtime.rs","Cargo.toml")

def sha(path):return digest(path.read_bytes())
def require_hash(path,wanted):
    if not path.is_file() or sha(path)!=wanted:raise RuntimeError("identity mismatch: "+path.name)
def check_identity(sidecar,identity_sha,guest,wasm):
    raw=(sidecar/"identity.json").read_bytes()
    if digest(raw)!=identity_sha:raise RuntimeError("sidecar manifest is not the pinned identity")
    e=json.loads(raw)
    if e["schema"]!="igata.typed_scalar.sidecar.v1":raise RuntimeError("unsupported sidecar manifest")
    if set(e["proof_artifacts"])!=set(ARTIFACTS) or set(e["ordinary_generated_hashes"])!=set(GUEST_FILES):
        raise RuntimeError("unexpected artifact identity inventory")
    require_hash(wasm,e["input_sha256"])
    for name in GUEST_FILES:require_hash(guest/name,e["ordinary_generated_hashes"][name])
    for name in ARTIFACTS:require_hash(sidecar/name,e["proof_artifacts"][name])
    functions=decode(wasm.read_bytes())
    f=functions[e["function"]["index"]]
    if f.record()!=e["function"]:raise RuntimeError("selected source function identity differs")
    bindings=checked_bindings((guest/"src/lib.rs").read_text(),(guest/"src/part0.rs").read_text(),functions)
    dispatcher,export,func,target=bindings[f.index]
    if (target!=e["dispatcher_index"] or export!=e["export_lookup"] or func!=e["func_entry"]
            or digest(dispatcher[1].encode())!=e["actual_dispatch_sha256"]):
        raise RuntimeError("selected actual dispatcher identity differs")
    return e

def consume(args):
    e=check_identity(args.sidecar,args.identity_sha256,args.guest,args.input_wasm)
    out=args.output;out.mkdir(parents=True,exist_ok=False)
    for n in ARTIFACTS:(out/n).write_bytes((args.sidecar/n).read_bytes())
    (out/"identity.json").write_bytes((args.sidecar/"identity.json").read_bytes())
    arity=e["function"]["arity"];cost=2*(arity+2)
    base=(HERE/"typed_scalar_sidecar_consumer.rs.in").read_text()
    base=base.replace("@SCRATCH@",str(arity)).replace("@SLOTS@",str(2*arity)).replace("@COST@",str(cost))
    value="final(x)@[0] == operation_value(after_one(old(x)@))"
    fuel=f"final(rt).limits.fuel == old(rt).limits.fuel - {cost}"
    frame="final(hi)@ == old(hi)@"
    cases={
        "positive":(base,None),
        "wrong_value":(replace_once(base,value,value+" ^ 1u64"),("postcondition not satisfied",value+" ^ 1u64")),
        "wrong_fuel":(replace_once(base,fuel,f"final(rt).limits.fuel == old(rt).limits.fuel - {cost-1}"),
                       ("postcondition not satisfied",f"final(rt).limits.fuel == old(rt).limits.fuel - {cost-1}")),
        "wrong_frame":(replace_once(base,frame,"final(hi)@.len() == old(hi)@.len()+1"),
                        ("postcondition not satisfied","final(hi)@.len() == old(hi)@.len()+1")),
    }
    results={}
    # The consumer directory contains only the imported binary proof
    # artifacts, identity, and its own source, never the producer source.
    for name,(src,expected) in cases.items():
        check_identity(out,args.identity_sha256,args.guest,args.input_wasm)
        file=out/(name+".rs");file.write_text(src)
        results[name]=result(args.verus,["--crate-type","lib","--num-threads","1","--no-cheating","-L","dependency=.",
            "--import","wasm_semantics=wasm_semantics.vir","--extern","wasm_semantics=libwasm_semantics.rlib",
            "--import","igata_scalar_proof=igata_scalar_proof.vir","--extern","igata_scalar_proof=libigata_scalar_proof.rlib",file.name],
            out,file.with_suffix(".log"),expected,args.timeout)
        if name!="positive" and results[name]["verified"]!=results["positive"]["verified"]-1:
            raise RuntimeError("downstream wrong obligation rejected")
    check_identity(out,args.identity_sha256,args.guest,args.input_wasm)
    receipt={"status":"verified_source_free_sidecar_consumer","pinned_identity_sha256":args.identity_sha256,
        "selected_function":e["function"],"producer_imports":list(ARTIFACTS),"model_fuel_two_calls":cost,
        "native_Instance_invoke_refinement":"unproved","results":results,
        "consumer_sources":{n:sha(out/(n+".rs")) for n in cases},
        "verifier_version":subprocess.check_output([str(args.verus),"--version"],text=True).strip()}
    put(out/"evidence.json",receipt)
    return receipt

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--sidecar",type=pathlib.Path,required=True)
    p.add_argument("--identity-sha256",required=True)
    p.add_argument("--guest",type=pathlib.Path,required=True)
    p.add_argument("--input-wasm",type=pathlib.Path,required=True)
    p.add_argument("--verus",type=pathlib.Path,required=True)
    p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--timeout",type=int,default=120)
    a=p.parse_args()
    for name in ("sidecar","guest","input_wasm","verus","output"):
        setattr(a,name,getattr(a,name).resolve())
    print(json.dumps(consume(a),indent=2))
if __name__=="__main__":main()
