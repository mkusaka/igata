#!/usr/bin/env python3
"""Source-free independent consumer of a verified actual named signed i64 division artifact."""
from __future__ import annotations
import argparse,json,pathlib,shutil,subprocess,sys
sys.dont_write_bytecode=True
from typed_division_wasm import decode
from verify_typed_division import bindings,FILES
from verify_division import project_native
from verify_chain import digest,replace_once
from verify_downstream_chain import result
from verify_typed_scalar import put
HERE=pathlib.Path(__file__).resolve().parent
ARTIFACTS=("igata_division_proof.vir","libigata_division_proof.rlib","typed_control_spec.vir","libtyped_control_spec.rlib")
def sha(p):return digest(p.read_bytes())
def require_hash(p,h):
    if not p.is_file() or p.is_symlink() or sha(p)!=h:raise RuntimeError("division sidecar identity mismatch: "+p.name)
def check_identity(sidecar,pin,guest,wasm):
    require_hash(sidecar/"identity.json",pin);e=json.loads((sidecar/"identity.json").read_text())
    if e.get("schema")!="igata.typed_division.sidecar.v1" or set(e["proof_artifacts"])!=set(ARTIFACTS) or set(e["ordinary_generated_hashes"])!=set(FILES):raise RuntimeError("unexpected division sidecar identity inventory")
    require_hash(wasm,e["input_sha256"])
    for n,h in e["ordinary_generated_hashes"].items():require_hash(guest/n,h)
    for n,h in e["proof_artifacts"].items():require_hash(sidecar/n,h)
    fns=decode(wasm.read_bytes());i=e["function"]["index"]
    if type(i) is not int or not 0<=i<len(fns) or fns[i].record()!=e["function"] or fns[i].canonical_op!="i64_div_s":raise RuntimeError("selected independent signed division source differs")
    d,entry,target,w=bindings((guest/"src/lib.rs").read_text(),(guest/"src/part0.rs").read_text(),fns)[i]
    if (target,entry,w,digest(d[1].encode()))!=(e["dispatcher_index"],e["func_entry"],e["typed_export_wrapper_sha256"],e["actual_dispatch_sha256"]):raise RuntimeError("selected actual signed division dispatcher differs")
    native,projection=project_native((guest/"src/runtime.rs").read_text(),fns[i].canonical_op)
    if (digest(native.encode()),digest(projection.encode()))!=(e["actual_native_binary_body_sha256"],e["selected_native_projection_sha256"]):raise RuntimeError("selected native signed division projection differs")
    return e
def consume(a):
    e=check_identity(a.sidecar,a.identity_sha256,a.guest,a.input_wasm);out=a.output;out.mkdir(parents=True,exist_ok=False)
    for n in (*ARTIFACTS,"identity.json"):shutil.copyfile(a.sidecar/n,out/n)
    base=(HERE/"typed_division_sidecar_consumer.rs.in").read_text()
    mutations={
      "wrong_zero":("old(x)@[1]==0 ==> result==Err(Trap::IntegerDivisionByZero)","old(x)@[1]==0 ==> result==Err(Trap::IntegerOverflow)"),
      "wrong_overflow":("result==Err(Trap::IntegerOverflow) && final(rt).limits.fuel==old(rt).limits.fuel-3,\n        old(rt).limits.fuel==3 &&","result==Err(Trap::IntegerDivisionByZero) && final(rt).limits.fuel==old(rt).limits.fuel-3,\n        old(rt).limits.fuel==3 &&"),
      "wrong_value":("== I64NumericResult::Value(final(x)@[0])","== I64NumericResult::Value(final(x)@[0] ^ 1u64)"),
      "wrong_fuel":("final(rt).limits.fuel == old(rt).limits.fuel-4","final(rt).limits.fuel == old(rt).limits.fuel-5"),
      "wrong_frame":("final(hi)@ == old(hi)@","final(hi)@.len() == old(hi)@.len()+1")}
    cases={"positive":(base,None)}
    for n,(old,new) in mutations.items():
        marker=new.splitlines()[0]
        cases[n]=(replace_once(base,old,new),("postcondition not satisfied",marker))
    flags=["--crate-type","lib","--num-threads","1","--no-cheating","-L","dependency=.","--import","typed_control_spec=typed_control_spec.vir","--extern","typed_control_spec=libtyped_control_spec.rlib","--import","igata_division_proof=igata_division_proof.vir","--extern","igata_division_proof=libigata_division_proof.rlib"]
    rs={}
    for n,(source,expected) in cases.items():
        check_identity(out,a.identity_sha256,a.guest,a.input_wasm);f=out/(n+".rs");f.write_text(source)
        r=result(a.verus,[*flags,f.name],out,f.with_suffix(".log"),expected,a.timeout)
        if n!="positive" and r["verified"]!=rs["positive"]["verified"]-1:raise RuntimeError("division downstream mutation proof count differs")
        rs[n]=r
    check_identity(out,a.identity_sha256,a.guest,a.input_wasm)
    allowed=set(ARTIFACTS)|{"identity.json"}|{n+s for n in cases for s in (".rs",".log")}
    if set(p.name for p in out.iterdir())!=allowed:raise RuntimeError("unexpected producer source or artifact in division consumer directory")
    receipt={"status":"verified_source_free_named_signed_division_consumer","identity_sha256":a.identity_sha256,"selected_function":e["function"],"dispatcher_index":e["dispatcher_index"],"imported_proof_artifacts":list(ARTIFACTS),"results":rs,"consumer_sources":{n:sha(out/(n+".rs")) for n in cases},"native_Instance_invoke_refinement":"unproved","verifier_version":subprocess.check_output([str(a.verus),"--version"],text=True).strip()};put(out/"evidence.json",receipt);return receipt
def main():
    p=argparse.ArgumentParser(description=__doc__)
    for n in ("sidecar","guest","input-wasm","verus","output"):p.add_argument("--"+n,type=pathlib.Path,required=True)
    p.add_argument("--identity-sha256",required=True);p.add_argument("--timeout",type=int,default=120);a=p.parse_args()
    for n in ("sidecar","guest","input_wasm","verus","output"):setattr(a,n,getattr(a,n).resolve())
    print(json.dumps(consume(a),indent=2))
if __name__=="__main__":main()
