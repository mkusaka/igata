#!/usr/bin/env python3
"""Source-free bitcount proof sidecar import and independently pinned identity checks."""
from __future__ import annotations
import argparse,json,pathlib,subprocess,sys
sys.dont_write_bytecode=True
from verify_chain import digest,replace_once
from verify_downstream_chain import result
from typed_bitcount_wasm import decode
from verify_typed_bitcount import bindings
from verify_bitcounts import FILES,OPS
from verify_typed_scalar import put
HERE=pathlib.Path(__file__).resolve().parent
ARTIFACTS=("igata_bitcount_proof.vir","libigata_bitcount_proof.rlib","typed_control_spec.vir","libtyped_control_spec.rlib")

def sha(p):return digest(p.read_bytes())
def require_hash(p,h):
    if not p.is_file() or p.is_symlink() or sha(p)!=h:raise RuntimeError("bitcount sidecar identity mismatch: "+p.name)
def check_identity(sidecar,pin,guest,wasm):
    require_hash(sidecar/"identity.json",pin);e=json.loads((sidecar/"identity.json").read_text())
    if e.get("schema")!="igata.typed_bitcount.sidecar.v1" or set(e["proof_artifacts"])!=set(ARTIFACTS) or set(e["ordinary_generated_hashes"])!=set(FILES):raise RuntimeError("unexpected bitcount sidecar identity inventory")
    require_hash(wasm,e["input_sha256"])
    for n,h in e["ordinary_generated_hashes"].items():require_hash(guest/n,h)
    for n,h in e["proof_artifacts"].items():require_hash(sidecar/n,h)
    fns=decode(wasm.read_bytes());index=e["function"]["index"]
    if type(index) is not int or not 0<=index<len(fns) or fns[index].record()!=e["function"]:raise RuntimeError("selected bitcount source identity differs")
    d,target,row,w=bindings((guest/"src/lib.rs").read_text(),(guest/"src/part0.rs").read_text(),fns)[index]
    if (target,row,w,digest(d[1].encode()))!=(e["dispatcher_index"],e["func_entry"],e["typed_wrapper_sha256"],e["actual_dispatch_sha256"]):raise RuntimeError("selected actual bitcount dispatcher identity differs")
    return e

def consume(a):
    e=check_identity(a.sidecar,a.identity_sha256,a.guest,a.input_wasm);out=a.output;out.mkdir(parents=True,exist_ok=False)
    for n in ARTIFACTS:(out/n).write_bytes((a.sidecar/n).read_bytes())
    (out/"identity.json").write_bytes((a.sidecar/"identity.json").read_bytes())
    width,op,_=OPS[e["function"]["canonical_op"]];source={"clz":"count_leading_zero","ctz":"count_trailing_zero","popcnt":"count_set_bits"}[op]
    raw="raw as u32 as u64" if width==32 else "raw"
    expr=f"{source}({raw},{width}) as u64"
    base=replace_once((HERE/"typed_bitcount_sidecar_consumer.rs.in").read_text(),"@SOURCE_VALUE@",expr)
    value="final(x)@[0] == independent_value(independent_value(old(x)@[0]))";fuel="final(rt).limits.fuel == old(rt).limits.fuel-6";frame="final(hi)@ == old(hi)@"
    changed_value="final(x)@[0] == (independent_value(independent_value(old(x)@[0])) ^ 1u64)"
    cases={"positive":(base,None),"wrong_value":(replace_once(base,value,changed_value),("postcondition not satisfied",changed_value)),
        "wrong_fuel":(replace_once(base,fuel,"final(rt).limits.fuel == old(rt).limits.fuel-5"),("postcondition not satisfied","final(rt).limits.fuel == old(rt).limits.fuel-5")),
        "wrong_frame":(replace_once(base,frame,"final(hi)@.len() == old(hi)@.len()+1"),("postcondition not satisfied","final(hi)@.len() == old(hi)@.len()+1"))}
    flags=["--crate-type","lib","--num-threads","1","--no-cheating","-L","dependency=.","--import","typed_control_spec=typed_control_spec.vir","--extern","typed_control_spec=libtyped_control_spec.rlib","--import","igata_bitcount_proof=igata_bitcount_proof.vir","--extern","igata_bitcount_proof=libigata_bitcount_proof.rlib"]
    results={}
    for n,(src,expected) in cases.items():
        check_identity(out,a.identity_sha256,a.guest,a.input_wasm);file=out/(n+".rs");file.write_text(src)
        r=result(a.verus,[*flags,file.name],out,file.with_suffix(".log"),expected,a.timeout)
        if n!="positive" and r["verified"]!=results["positive"]["verified"]-1:raise RuntimeError("bitcount downstream negative proof function count differs")
        results[n]=r
    check_identity(out,a.identity_sha256,a.guest,a.input_wasm)
    allowed=set(ARTIFACTS)|{"identity.json"}|{n+suffix for n in cases for suffix in (".rs",".log")}
    if set(p.name for p in out.iterdir())!=allowed:raise RuntimeError("unexpected source or artifact in source-free consumer directory")
    receipt={"status":"verified_source_free_typed_bitcount_consumer","identity_sha256":a.identity_sha256,"selected_function":e["function"],"dispatcher_index":e["dispatcher_index"],
        "imported_proof_artifacts":list(ARTIFACTS),"model_fuel_two_calls":6,"model_independent_source_result":True,"ordinary_native_Instance_invoke_refinement":"unproved",
        "results":results,"consumer_sources":{n:sha(out/(n+".rs")) for n in cases},"verifier_version":subprocess.check_output([str(a.verus),"--version"],text=True).strip()}
    put(out/"evidence.json",receipt);return receipt

def main():
    p=argparse.ArgumentParser(description=__doc__)
    for k in ("sidecar","guest","input-wasm","verus","output"):p.add_argument("--"+k,type=pathlib.Path,required=True)
    p.add_argument("--identity-sha256",required=True);p.add_argument("--timeout",type=int,default=120);a=p.parse_args()
    for n in ("sidecar","guest","input_wasm","verus","output"):setattr(a,n,getattr(a,n).resolve())
    print(json.dumps(consume(a),indent=2))
if __name__=="__main__":main()
