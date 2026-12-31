#!/usr/bin/env python3
"""Automatically attach actual reinterpret verification to narrow arbitrary Wasm."""
from __future__ import annotations
import argparse,json,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from typed_float_wasm import decode,UnsupportedWasm,MAX_MODULE_BYTES
from verify_float_reinterpret import CRATE,CORE,make,source_export
from verify_chain import HERE,DISPATCH_SIG,digest,function_parts,replace_once
from verify_control import RUNTIME_PREFIX,tick_tail
from verify_compare_convert import resource_gate
from verify_i64 import verify
from verify_typed_scalar import put

def bindings(lib,part,functions):
    _,lookup=function_parts(lib,"fn export(name:&str)->Option<usize>")
    lines=lookup.splitlines()
    expected={f'"{f.export}"=>Some({f.index}),' for f in functions}
    if lines[:1]!=["{match name{"] or lines[-1:]!=["_=>None}}"] or set(lines[1:-1])!=expected or len(lines[1:-1])!=len(expected):
        raise ValueError("actual typed float exports differ")
    m=re.search(r"static FUNCS:&\[Func\]=&\[\n(.*?)\n\];",lib,re.S)
    if not m or len(m.group(1).splitlines())!=len(functions):raise ValueError("actual FUNC inventory differs")
    table=m.group(1).splitlines();bound={};targets={}
    for f,row in zip(functions,table):
        match=re.fullmatch(r"Func::scalar\(1,1,2,Some\(f(\d+)\)\),",row)
        if not match:raise ValueError("unexpected typed float FUNC")
        target=int(match.group(1))
        if target>f.index:raise ValueError("forward or invalid dispatcher alias")
        orig=functions[target]
        if (orig.canonical_op,orig.param_type,orig.result_type,orig.body_sha256)!=(f.canonical_op,f.param_type,f.result_type,f.body_sha256):
            raise ValueError("actual dispatcher alias changes independent source semantics")
        w=function_parts(lib,f"pub fn export_{f.export}(&mut self,a0:{f.param_type})->Result<{f.result_type},Trap>")
        arg="a0.to_bits() as u64" if f.param_type.startswith("f") else "a0 as u32 as u64" if f.param_type=="i32" else "a0 as u64"
        val=f"v[0] as {f.result_type}" if f.result_type.startswith("i") else f"{f.result_type}::from_bits(v[0] as _)"
        if w[1]!=f"{{let v=self.execute({f.index},&[{arg},])?;Ok({val})}}":raise ValueError("actual typed float wrapper differs")
        disp=function_parts(part,DISPATCH_SIG.replace("fn f0(",f"fn f{target}(",1))
        if disp[1].count("rt.tick(2)?;")!=1 or disp[1].count("rt.tick(1)?;")!=1 or len(re.findall(r"x\[1\]=([^;]+);",disp[1]))!=1:
            raise ValueError("actual reinterpret dispatch shape outside proof cut")
        bound[f.index]=(disp,target,row,digest("".join(w).encode()));targets[f.index]=target
    if any(targets[t]!=t for t in targets.values()):raise ValueError("noncanonical chained alias")
    if sorted(map(int,re.findall(r"pub fn f(\d+)\(",part)))!=sorted(set(targets.values())):
        raise ValueError("actual typed float dispatchers differ from complete source mapping")
    return bound

def binding_controls(lib,part,fns,bound):
    f=fns[0];target=bound[f.index][1]
    match=re.search(r"static FUNCS:&\[Func\]=&\[\n(.*?)\n\];",lib,re.S)
    rows=match.group(1).splitlines()
    def changed_row(i,target):
        repl=rows.copy();repl[i]=replace_once(rows[i],f"Some(f{bound[i][1]})",f"Some(f{target})")
        return lib[:match.start(1)]+"\n".join(repl)+lib[match.end(1):]
    controls=[
       ("wrong_export_index",replace_once(lib,f'"{f.export}"=>Some({f.index}),',f'"{f.export}"=>Some({len(fns)}),'),part),
       ("wrong_func_dispatch",changed_row(f.index,999),part),
       ("extra_dispatcher",lib,part+"\npub fn f999(){}\n"),
       ("wrong_typed_execute_index",replace_once(lib,f"self.execute({f.index},&[",f"self.execute({len(fns)},&["),part)]
    alias=next((f for f in fns if bound[f.index][1]!=f.index),None)
    if alias is not None:
        alt=next((f for f in fns if f.canonical_op!=alias.canonical_op),None)
        if alt is not None:controls.append(("wrong_deduplicated_alias",changed_row(alias.index,bound[alt.index][1]),part))
    rejected=[]
    for label,l,p in controls:
        try:bindings(l,p,fns)
        except ValueError:rejected.append(label)
        else:raise RuntimeError("altered typed float mapping accepted")
    return rejected

def run(a):
    out=a.output;out.mkdir(parents=True,exist_ok=False);raw=None
    try:
        if a.input_wasm.stat().st_size>MAX_MODULE_BYTES:raise UnsupportedWasm("module exceeds typed float byte limit")
        raw=a.input_wasm.read_bytes();functions=decode(raw)
    except UnsupportedWasm as exc:
        put(out/"unsupported.json",{"status":"unsupported_input","reason":str(exc),"input_bytes":a.input_wasm.stat().st_size,
           "input_sha256":None if raw is None else digest(raw),"compiler_invoked":False,"solver_invoked":False})
        print("UNSUPPORTED INPUT:",exc);return 2
    (out/"input.wasm").write_bytes(raw)
    decoded={"status":"admitted_typed_float_reinterpret_subset","input_sha256":digest(raw),"functions":[f.record() for f in functions]}
    put(out/"decoded.json",decoded)
    resource_gate(a,out,"actual named float generation")
    guest=out/"guest";subprocess.run([str(a.igata_bin),"compile",str(out/"input.wasm"),"-o",str(guest)],check=True,timeout=a.timeout)
    try:
        files=("src/part0.rs","src/runtime.rs","src/lib.rs","Cargo.toml")
        data={n:(guest/n).read_bytes() for n in files};part,lib,runtime=[data[n].decode() for n in ("src/part0.rs","src/lib.rs","src/runtime.rs")]
        if list((guest/"src").glob("part*.rs"))!=[guest/"src/part0.rs"] or lib.count("pub const WIDE:bool=false;")!=1:
            raise ValueError("actual named float layout outside proof cut")
        rows=bindings(lib,part,functions);controls=binding_controls(lib,part,functions,rows)
        whole,tail=tick_tail(runtime)
        prefix=RUNTIME_PREFIX.replace("mod wasm_semantics;\nuse wasm_semantics::*;",
            f"extern crate {CRATE};\nuse {CRATE}::*;\nuse {CORE}::*;")+"{\n"+tail+"\n}\n"
        e={"status":"prepared_not_verified","scope":"arbitrary admitted Wasm direct named unary reinterpret functions only; actual export/FUNC/alias, typed wrapper and exact dispatcher contracts with independent FloatFrame source transition",
           "input_sha256":digest(raw),"decoded_sha256":digest((out/"decoded.json").read_bytes()),"compiler_sha256":digest(a.igata_bin.read_bytes()),
           "ordinary_generated_hashes":{n:digest(b) for n,b in data.items()},"native_tick_sha256":digest(whole.encode()),
           "native_tick_tail_sha256":digest(tail.encode()),"binding_negative_controls":controls,"functions":[],"dispatchers":{}}
        for f in functions:
            d,target,row,w=rows[f.index]
            e["functions"].append({**f.record(),"dispatcher_index":target,"func_entry":row,"typed_wrapper_sha256":w,"actual_dispatch_sha256":digest(d[1].encode())})
            if str(target) in e["dispatchers"]:continue
            case=out/f"f{target}";case.mkdir()
            expr=re.findall(r"x\[1\]=([^;]+);",d[1])[0]
            candidates={"positive":d,"wrong_value":(d[0],replace_once(d[1],f"x[1]={expr};",f"x[1]=({expr})^1u64;")),
                 "wrong_fuel":(d[0],replace_once(d[1],"rt.tick(2)?;","rt.tick(1)?;"))}
            rec={"canonical_op":f.canonical_op,"actual_dispatch_sha256":digest(d[1].encode()),"candidates":{},"results":{}}
            for n,body in candidates.items():
                file=case/(n+".rs");file.write_text(make(f.canonical_op,target,prefix,body));rec["candidates"][n]=digest(file.read_bytes())
            e["dispatchers"][str(target)]=rec
        if any((guest/n).read_bytes()!=b for n,b in data.items()):raise RuntimeError("ordinary named float source changed")
        put(out/"evidence.json",e)
    except (ValueError,FileNotFoundError) as exc:
        put(out/"unsupported_output.json",{"status":"generated_output_unverified","reason":str(exc),
            "input_sha256":digest(raw),"compiler_invoked":True,"solver_invoked":False})
        print("UNSUPPORTED GENERATED OUTPUT:",exc);return 3
    if a.prepare_only:
        print("PREPARED ONLY:",len(functions),"exports,",len(e["dispatchers"]),"distinct dispatchers")
        return 0
    model,hashes,receipt,source_result,artifacts=source_export(a,out)
    e.update(source_hashes=hashes,source_receipt_sha256=receipt,source_export=source_result,source_artifacts=artifacts)
    put(out/"evidence.json",e)
    flags=["--crate-type","lib","--num-threads","1","--no-cheating",
           "--import",f"{CRATE}={model/(CRATE+'.vir')}","--extern",f"{CRATE}={model/('lib'+CRATE+'.rlib')}"]
    expect={"positive":None,"wrong_value":("invariant not satisfied at end of loop body","partial_slots(entry,x@)",1),
            "wrong_fuel":("invariant not satisfied at end of loop body","rt.limits.fuel==entry_fuel-2",1)}
    for t,row in e["dispatchers"].items():
        case=out/f"f{t}"
        for n,h in row["candidates"].items():
            resource_gate(a,out,f"named float f{t}/{n}")
            file=case/(n+".rs")
            if digest(file.read_bytes())!=h or any(digest((model/name).read_bytes())!=v for name,v in artifacts.items()):
                raise RuntimeError("typed float proof/source artifact changed")
            result=verify(a.verus,[*flags,file.name],case,file.with_suffix(".log"),expect[n],a.timeout)
            if n!="positive" and result["verified"]!=row["results"]["positive"]["verified"]-1:raise RuntimeError("typed float negative unexpected proof count")
            row["results"][n]=result;put(out/"evidence.json",e)
    if any((guest/n).read_bytes()!=b for n,b in data.items()):raise RuntimeError("ordinary named float artifact changed")
    e["status"]="verified_named_typed_float_reinterpret_artifact";e["verifier_version"]=subprocess.check_output([str(a.verus),"--version"],text=True).strip()
    put(out/"evidence.json",e)
    return 0

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--igata-bin",type=pathlib.Path,required=True)
    p.add_argument("--input-wasm",type=pathlib.Path,required=True);p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--source-dir",type=pathlib.Path,default=HERE);p.add_argument("--source-proof",type=pathlib.Path)
    p.add_argument("--verus",type=pathlib.Path);p.add_argument("--prepare-only",action="store_true")
    p.add_argument("--timeout",type=int,default=180);p.add_argument("--min-free-bytes",type=int,default=0);p.add_argument("--pause-file",type=pathlib.Path)
    a=p.parse_args()
    if not a.prepare_only and a.verus is None:p.error("--verus is required for actual verification")
    for n in ("igata_bin","input_wasm","output","source_dir","source_proof","verus","pause_file"):
        if getattr(a,n)is not None:setattr(a,n,getattr(a,n).resolve())
    raise SystemExit(run(a))
if __name__=="__main__":main()
