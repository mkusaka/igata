#!/usr/bin/env python3
"""Automatically attach actual bitcount proof contracts to admitted named Wasm."""
from __future__ import annotations
import argparse,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from typed_bitcount_wasm import decode,UnsupportedWasm,MAX_MODULE_BYTES
from verify_bitcounts import OPS,FILES,make
# Existing exact unary export/FUNC/typed-wrapper/alias checker is independent
# of the operation family. We additionally check the correct count intrinsic.
from verify_typed_float import bindings as unary_bindings,binding_controls as unary_controls
from verify_chain import digest,replace_once
from verify_control import RUNTIME_PREFIX,tick_tail
from verify_i64 import verify
from verify_compare_convert import mutate,resource_gate
from verify_typed_scalar import put
from verify_typed_store import reused_source
import verify_bitcounts as fixed

def bindings(lib,part,functions):
    rows=unary_bindings(lib,part,functions)
    for f in functions:
        if f.canonical_op not in OPS:raise ValueError("bitcount contract registry mismatch")
        bits,_,method=OPS[f.canonical_op];d,_,_,_=rows[f.index]
        if f.param_type!=f"i{bits}" or f.result_type!=f.param_type or d[1].count(f"x[1]=(x[0] as u{bits}).{method}() as u64;")!=1:
            raise ValueError("actual typed bitcount intrinsic/type differs")
    return rows

def controls(lib,part,functions,rows):
    result=unary_controls(lib,part,functions,rows)
    f=functions[0];bits,_,method=OPS[f.canonical_op];old=f"x[1]=(x[0] as u{bits}).{method}() as u64;"
    # By exact dispatcher text, not by globally replacing a possibly repeated
    # expression in the generated part file.
    d,_,_,_=rows[f.index];sig,body=d;other="count_ones" if method!="count_ones" else "leading_zeros"
    altered=replace_once(part,sig+body,sig+replace_once(body,old,old.replace(method,other)))
    try:bindings(lib,altered,functions)
    except ValueError:result.append("wrong_count_intrinsic")
    else:raise RuntimeError("altered exact bitcount body accepted")
    return result

def run(a):
    out=a.output;out.mkdir(parents=True,exist_ok=False);raw=None
    try:
        if a.input_wasm.stat().st_size>MAX_MODULE_BYTES:raise UnsupportedWasm("bitcount input exceeds byte bound")
        raw=a.input_wasm.read_bytes();functions=decode(raw)
    except UnsupportedWasm as exc:
        put(out/"unsupported.json",{"status":"unsupported_input","reason":str(exc),"input_sha256":None if raw is None else digest(raw),"compiler_invoked":False,"solver_invoked":False})
        print("UNSUPPORTED INPUT:",exc);return 2
    (out/"input.wasm").write_bytes(raw);put(out/"decoded.json",{"status":"admitted_typed_bitcount_subset","input_sha256":digest(raw),"functions":[f.record() for f in functions]})
    resource_gate(a,out,"actual named bitcount generation");guest=out/"guest"
    subprocess.run([str(a.igata_bin),"compile",str(out/"input.wasm"),"-o",str(guest)],check=True,timeout=a.timeout)
    model,crate,artifacts,semantics,source_export,receipt=reused_source(a)
    try:
        data={n:(guest/n).read_bytes() for n in FILES};part,lib,runtime=[data[n].decode() for n in ("src/part0.rs","src/lib.rs","src/runtime.rs")]
        if list((guest/"src").glob("part*.rs"))!=[guest/"src/part0.rs"] or lib.count("pub const WIDE:bool=false;")!=1:raise ValueError("unsupported named bitcount layout")
        rows=bindings(lib,part,functions);rejected=controls(lib,part,functions,rows);whole,tail=tick_tail(runtime)
        prefix=RUNTIME_PREFIX.replace("mod wasm_semantics;\nuse wasm_semantics::*;",f"extern crate {crate};\nuse {crate}::wasm_semantics::*;\nuse vstd::std_specs::bits::*;\nuse vstd::bits::nat_count_ones;")+"{\n"+tail+"\n}\n"
        helper=(fixed.HERE/"bitcount_bridge.rs.in").read_text()
        e={"status":"prepared_not_verified","scope":"arbitrary admitted directly exported unary bitcount Wasm functions; complete typed actual wrapper/FUNC/alias and exact generated dispatch, independent source semantics, deterministic tick-tail and modeled store frame; no general compiler/native polling refinement",
           "input_sha256":digest(raw),"decoded_sha256":digest((out/"decoded.json").read_bytes()),"compiler_sha256":digest(a.igata_bin.read_bytes()),
           "ordinary_generated_hashes":{n:digest(b) for n,b in data.items()},"native_tick_sha256":digest(whole.encode()),"native_tick_tail_sha256":digest(tail.encode()),
           "independent_semantics_sha256":semantics,"source_export":source_export,"source_artifacts":artifacts,"reused_source_receipt_sha256":receipt,
           "bridge_helper_sha256":digest(helper.encode()),"binding_negative_controls":rejected,"functions":[],"dispatchers":{}}
        for f in functions:
            d,target,row,w=rows[f.index];e["functions"].append({**f.record(),"dispatcher_index":target,"func_entry":row,"typed_wrapper_sha256":w,"actual_dispatch_sha256":digest(d[1].encode())})
            if str(target) in e["dispatchers"]:continue
            case=out/f"f{target}";case.mkdir();candidates={"positive":d,"wrong_value":mutate(d,1),"wrong_fuel":(d[0],replace_once(d[1],"rt.tick(2)?;","rt.tick(1)?;"))}
            rec={"canonical_op":f.canonical_op,"actual_dispatch_sha256":digest(d[1].encode()),"candidates":{},"results":{}}
            for n,body in candidates.items():
                file=case/(n+".rs");file.write_text(make(f.canonical_op,target,prefix,body,helper));rec["candidates"][n]=digest(file.read_bytes())
            e["dispatchers"][str(target)]=rec
        if any((guest/n).read_bytes()!=b for n,b in data.items()):raise RuntimeError("ordinary named bitcount source changed")
        put(out/"evidence.json",e)
    except (ValueError,FileNotFoundError) as exc:
        put(out/"unsupported_output.json",{"status":"generated_output_unverified","reason":str(exc),"input_sha256":digest(raw),"compiler_invoked":True,"solver_invoked":False});print("UNSUPPORTED GENERATED OUTPUT:",exc);return 3
    if a.prepare_only:print("PREPARED ONLY:",len(functions),"exports,",len(e["dispatchers"]),"distinct dispatchers");return 0
    flags=["--crate-type","lib","--num-threads","1","--no-cheating","--import",f"{crate}={model/(crate+'.vir')}","--extern",f"{crate}={model/('lib'+crate+'.rlib')}"]
    expect={"positive":None,"wrong_value":("invariant not satisfied at end of loop body","partial_slots(entry,x@)",1),"wrong_fuel":("invariant not satisfied at end of loop body","rt.limits.fuel==entry_fuel-2",1)}
    for t,row in e["dispatchers"].items():
        case=out/f"f{t}"
        for n,h in row["candidates"].items():
            resource_gate(a,out,f"named bitcount f{t}/{n}");file=case/(n+".rs")
            if digest(file.read_bytes())!=h or any(digest((model/file).read_bytes())!=v for file,v in artifacts.items()):raise RuntimeError("named bitcount proof/source artifact changed")
            result=verify(a.verus,[*flags,file.name],case,file.with_suffix(".log"),expect[n],a.timeout)
            if n!="positive" and result["verified"]!=row["results"]["positive"]["verified"]-1:raise RuntimeError("named bitcount mutant unexpected proof count")
            row["results"][n]=result;put(out/"evidence.json",e)
    if any((guest/n).read_bytes()!=b for n,b in data.items()):raise RuntimeError("ordinary named bitcount artifact changed")
    e["status"]="verified_named_typed_bitcount_artifact";e["verifier_version"]=subprocess.check_output([str(a.verus),"--version"],text=True).strip();put(out/"evidence.json",e);return 0

def main():
    p=argparse.ArgumentParser(description=__doc__)
    for option in ("igata-bin","input-wasm","output","source-proof"):p.add_argument("--"+option,type=pathlib.Path,required=True)
    p.add_argument("--verus",type=pathlib.Path);p.add_argument("--prepare-only",action="store_true");p.add_argument("--min-free-bytes",type=int,default=0);p.add_argument("--pause-file",type=pathlib.Path);p.add_argument("--timeout",type=int,default=120)
    a=p.parse_args()
    if not a.prepare_only and a.verus is None:p.error("--verus required to verify actual generated code")
    for n in ("igata_bin","input_wasm","output","source_proof","verus","pause_file"):
        if getattr(a,n) is not None:setattr(a,n,getattr(a,n).resolve())
    raise SystemExit(run(a))
if __name__=="__main__":main()
