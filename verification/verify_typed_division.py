#!/usr/bin/env python3
"""Automatically attach exact actual division contracts to named admitted Wasm functions."""
from __future__ import annotations
import argparse,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from typed_division_wasm import decode,MAX_MODULE_BYTES,UnsupportedWasm
from verify_division import OPS,project_native,overlay
from verify_chain import DISPATCH_SIG,digest,function_parts,replace_once
from verify_i64 import verify,native_prefix
from verify_typed_store import reused_source
from verify_compare_convert import resource_gate
from verify_typed_scalar import put
FILES=("src/part0.rs","src/runtime.rs","src/lib.rs","Cargo.toml")
def bindings(lib,part,fns):
    _,lookup=function_parts(lib,"fn export(name:&str)->Option<usize>")
    lines=lookup.splitlines();expected={f'"{f.export}"=>Some({f.index}),' for f in fns}
    if lines[:1]!=["{match name{"] or lines[-1:]!=["_=>None}}"] or set(lines[1:-1])!=expected or len(lines[1:-1])!=len(expected):raise ValueError("actual division export mapping differs")
    m=re.search(r"static FUNCS:&\[Func\]=&\[\n(.*?)\n\];",lib,re.S)
    if not m or len(m[1].splitlines())!=len(fns):raise ValueError("actual division FUNC inventory differs")
    out={};targets={}
    for f,row in zip(fns,m[1].splitlines()):
        t=re.fullmatch(r"Func::scalar\(2,1,4,Some\(f(\d+)\)\),",row)
        if not t:raise ValueError("actual division FUNC frame invalid")
        target=int(t[1])
        if target>f.index or (fns[target].canonical_op,fns[target].body_sha256,fns[target].input_bits)!=(f.canonical_op,f.body_sha256,f.input_bits):raise ValueError("actual division alias differs from source type/body")
        bits,_,_,opcode,_,_=OPS[f.canonical_op]
        if (bits,bits,opcode,2)!=(f.input_bits,f.result_bits,f.opcode,f.arity):raise ValueError("division source/contract registry differs")
        cast=" as u32 as u64" if bits==32 else " as u64"
        w=function_parts(lib,f"pub fn export_{f.export}(&mut self,a0:i{bits},a1:i{bits})->Result<i{bits},Trap>")
        if w[1]!=f"{{let v=self.execute({f.index},&[a0{cast},a1{cast},])?;Ok(v[0] as i{bits})}}":raise ValueError("actual division typed wrapper differs")
        d=function_parts(part,DISPATCH_SIG.replace("fn f0(",f"fn f{target}(",1))
        if d[1].count(f"x[2]=binary({opcode},x[2],x[3])?;")!=1 or d[1].count("rt.tick(3)?;")!=1 or d[1].count("rt.tick(1)?;")!=1:raise ValueError("actual division instruction/metering mapping differs")
        out[f.index]=(d,row,target,digest("".join(w).encode()));targets[f.index]=target
    if any(targets[t]!=t for t in targets.values()) or sorted(map(int,re.findall(r"pub fn f(\d+)\(",part)))!=sorted(set(targets.values())):raise ValueError("actual division dispatcher inventory differs")
    return out
def controls(lib,part,runtime,fns,bound):
    f=fns[0];d,row,target,_=bound[f.index];mark=re.search(r"static FUNCS:&\[Func\]=&\[\n(.*?)\n\];",lib,re.S);rows=mark[1].splitlines()
    def changed(i,t):
        new=list(rows);new[i]=replace_once(rows[i],f"Some(f{bound[i][2]})",f"Some(f{t})")
        return lib[:mark.start(1)]+"\n".join(new)+lib[mark.end(1):]
    cases=[("wrong_export_index",replace_once(lib,f'"{f.export}"=>Some({f.index}),',f'"{f.export}"=>Some(999),'),part),
      ("wrong_func_target",changed(f.index,999),part),("wrong_typed_execute",replace_once(lib,f"self.execute({f.index},&[","self.execute(999,&["),part),
      ("extra_dispatcher",lib,part+"\npub fn f999(){}\n"),
      ("wrong_dispatch_opcode",lib,replace_once(part,d[0]+d[1],d[0]+replace_once(d[1],f"binary({f.opcode},","binary(0,")))]
    alias=next((r for r in fns if bound[r.index][2]!=r.index),None)
    if alias:
        other=next((r for r in fns if r.canonical_op!=alias.canonical_op),None)
        if other:cases.append(("wrong_deduplicated_alias",changed(alias.index,bound[other.index][2]),part))
    rejected=[]
    for n,l,p in cases:
        try:bindings(l,p,fns)
        except ValueError:rejected.append(n)
        else:raise RuntimeError("altered division binding accepted: "+n)
    native,_=project_native(runtime,f.canonical_op)
    bad=replace_once(native,"Ok(match op {",f"Ok(match op {{\n        0x{f.opcode:x} => 0,")
    try:project_native(replace_once(runtime,native,bad),f.canonical_op)
    except ValueError:rejected.append("overlapping_native_selector")
    else:raise RuntimeError("overlapping native selector accepted")
    return rejected
def candidates(f,prefix,runtime,d,target):
    bits,_,instr,code,expr,wrong_expr=OPS[f.canonical_op]
    native,projection=project_native(runtime,f.canonical_op)
    expect_native=("postcondition not satisfied","ensures result==expected_native(a,b)",2)
    rows={"positive":(projection,d,None),
      "wrong_value":(replace_once(projection,f"=> {expr},",f"=> {wrong_expr},"),d,expect_native),
      "wrong_trap":(replace_once(projection,"=> return Err(Trap::IntegerDivisionByZero),","=> return Err(Trap::IntegerOverflow),"),d,expect_native),
      "wrong_fuel":(projection,(d[0],replace_once(d[1],"rt.tick(1)?;","rt.tick(0)?;")),("postcondition not satisfied","division_outcome(old(x)@,final(x)@,old(rt).limits.fuel",2))}
    if instr=="DivS":rows["wrong_overflow"]=(replace_once(projection,".ok_or(Trap::IntegerOverflow)?",".ok_or(Trap::IntegerDivisionByZero)?"),d,expect_native)
    return {n:(replace_once(overlay(f.canonical_op,prefix,v,body,"pub const WIDE:bool=false;"),"let result=f0(rt,x,hi,0usize,base);",f"let result=f{target}(rt,x,hi,0usize,base);"),expected) for n,(v,body,expected) in rows.items()},digest(native.encode()),digest(projection.encode())
def run(a):
    out=a.output;out.mkdir(parents=True,exist_ok=False);raw=None
    try:
        if a.input_wasm.stat().st_size>MAX_MODULE_BYTES:raise UnsupportedWasm("division module exceeds proof input bound")
        raw=a.input_wasm.read_bytes();fns=decode(raw)
    except UnsupportedWasm as ex:
        put(out/"unsupported.json",{"status":"unsupported_input","reason":str(ex),"input_sha256":None if raw is None else digest(raw),"compiler_invoked":False,"solver_invoked":False});return 2
    (out/"input.wasm").write_bytes(raw);put(out/"decoded.json",{"input_sha256":digest(raw),"functions":[f.record() for f in fns]});guest=out/"guest"
    resource_gate(a,out,"actual named division generation")
    subprocess.run([str(a.igata_bin),"compile",str(out/"input.wasm"),"-o",str(guest)],check=True,timeout=a.timeout)
    model,crate,arts,semantics,source_result,source_receipt=reused_source(a)
    try:
        data={n:(guest/n).read_bytes() for n in FILES};part,runtime,lib=[data[n].decode() for n in FILES[:3]]
        if list((guest/"src").glob("part*.rs"))!=[guest/"src/part0.rs"] or lib.count("pub const WIDE:bool=false;")!=1:raise ValueError("unsupported division emitted layout")
        bound=bindings(lib,part,fns);rejected=controls(lib,part,runtime,fns,bound)
        prefix,whole,tail=native_prefix(runtime)
        prefix=replace_once(prefix,"extern crate wasm_semantics;\nuse wasm_semantics::*;",f"extern crate {crate};\nuse {crate}::wasm_semantics::*;")
        prefix=replace_once(prefix,"StackOverflow, Unreachable, FuelExhausted","StackOverflow, Unreachable, FuelExhausted, IntegerDivisionByZero, IntegerOverflow")
        e={"status":"prepared_not_verified","scope":"arbitrary admitted typed integer div_u/rem_u/div_s; exact native selected arm/casts/zero guard and generated dispatcher/export/FUNC; signed remainder, polling, host linking, native execution refinement outside proof",
           "input_sha256":digest(raw),"decoded_sha256":digest((out/"decoded.json").read_bytes()),"compiler_sha256":digest(a.igata_bin.read_bytes()),"ordinary_generated_hashes":{n:digest(v) for n,v in data.items()},
           "native_tick_sha256":digest(whole.encode()),"native_tick_tail_sha256":digest(tail.encode()),"independent_semantics_sha256":semantics,"source_artifacts":arts,"source_export":source_result,"reused_source_receipt_sha256":source_receipt,"binding_negative_controls":rejected,"functions":[],"dispatchers":{}}
        expects={}
        for f in fns:
            d,row,target,w=bound[f.index];e["functions"].append({**f.record(),"dispatcher_index":target,"func_entry":row,"typed_export_wrapper_sha256":w,"actual_dispatch_sha256":digest(d[1].encode())})
            key=str(target)
            if key in e["dispatchers"]:continue
            case=out/f"f{target}";case.mkdir();variants,native,projection=candidates(f,prefix,runtime,d,target)
            rec={"canonical_op":f.canonical_op,"actual_dispatch_sha256":digest(d[1].encode()),"actual_native_binary_body_sha256":native,"selected_native_projection_sha256":projection,"candidates":{},"results":{}};expects[key]={}
            for n,(source,expected) in variants.items():
                file=case/(n+".rs");file.write_text(source);rec["candidates"][n]=digest(file.read_bytes());expects[key][n]=expected
            e["dispatchers"][key]=rec
        put(out/"evidence.json",e)
    except (ValueError,FileNotFoundError) as ex:
        put(out/"unsupported_output.json",{"status":"generated_output_unverified","reason":str(ex),"input_sha256":digest(raw),"compiler_invoked":True,"solver_invoked":False});return 3
    if a.prepare_only:return 0
    flags=["--crate-type","lib","--num-threads","1","--no-cheating","--import",f"{crate}={model/(crate+'.vir')}","--extern",f"{crate}={model/('lib'+crate+'.rlib')}"]
    for t,row in e["dispatchers"].items():
        case=out/f"f{t}"
        for n,h in row["candidates"].items():
            resource_gate(a,out,f"named division f{t}/{n}");file=case/(n+".rs")
            if digest(file.read_bytes())!=h or any(digest((model/k).read_bytes())!=v for k,v in arts.items()):raise RuntimeError("exact candidate/source proof identity differs")
            r=verify(a.verus,[*flags,file.name],case,file.with_suffix(".log"),expects[t][n],a.timeout)
            if n!="positive" and r["verified"]!=row["results"]["positive"]["verified"]-1:raise RuntimeError("division mutation proof count differs")
            row["results"][n]=r;put(out/"evidence.json",e)
    if any((guest/n).read_bytes()!=v for n,v in data.items()):raise RuntimeError("ordinary generated division artifact changed")
    e["status"]="verified_named_typed_division_artifact";e["verifier_version"]=subprocess.check_output([str(a.verus),"--version"],text=True).strip();put(out/"evidence.json",e);return 0
def main():
    p=argparse.ArgumentParser(description=__doc__)
    for n in ("input-wasm","igata-bin","output","source-proof"):p.add_argument("--"+n,type=pathlib.Path,required=True)
    p.add_argument("--verus",type=pathlib.Path);p.add_argument("--prepare-only",action="store_true");p.add_argument("--timeout",type=int,default=120);p.add_argument("--min-free-bytes",type=int,default=0);p.add_argument("--pause-file",type=pathlib.Path);a=p.parse_args()
    if not a.prepare_only and a.verus is None:p.error("--verus required unless --prepare-only")
    for n in ("input_wasm","igata_bin","output","source_proof","verus","pause_file"):
        if getattr(a,n) is not None:setattr(a,n,getattr(a,n).resolve())
    raise SystemExit(run(a))
if __name__=="__main__":main()
