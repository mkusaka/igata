#!/usr/bin/env python3
"""Actual remaining i32 nontrapping arithmetic with independent semantics."""
from __future__ import annotations
import argparse,json,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from verify_chain import DISPATCH_SIG,LEAF_SIG,digest,function_parts,replace_once
from verify_control import RUNTIME_PREFIX,tick_tail
from verify_i64 import SPEC,LEAF_CONTRACT,LEAF_DISPATCH,LOOP_DISPATCH,BRIDGE,GHOST,LOOP,AFTER_COPY,verify
from verify_i32 import wrong_value
from verify_compare_convert import resource_gate
from verify_typed_scalar import put
from verify_typed_store import reused_source

OPS={
 "sub":("I32Sub","i32_sub(left as u32,right as u32) as u64","leaf"),
 "or":("I32Or","((left as u32) | (right as u32)) as u64","leaf"),
 "xor":("I32Xor","((left as u32) ^ (right as u32)) as u64","leaf"),
 "rotr":("I32Rotr","i32_rotr(left as u32,right as u32) as u64","leaf"),
 "shl":("I32Shl","i32_shl(left as u32,right as u32) as u64","loop"),
 "shr_u":("I32ShrU","i32_shr_u(left as u32,right as u32) as u64","loop"),
 "shr_s":("I32ShrS","i32_shr_s(left as u32,right as u32) as u64","loop"),
}
SHIFT="""
let ghost shift_raw=x@[0];
let ghost shift_left=shift_raw as u32;
let ghost shift_right=x@[1] as u32;
proof {
    assert(shift_right % 32u32 == (shift_right & 31u32)) by(bit_vector);
}
"""
SIGNED="""
proof {
    let n=shift_right & 31u32;
    assert((shift_right & 31u32)<=31u32) by(bit_vector);
    assert((shift_raw as i32)==((shift_raw as u32) as i32)) by(bit_vector);
    assert(n<=31u32 ==> ((shift_left as i32) >> n) as u32
        == if n==0u32 || shift_left<0x8000_0000u32 {
            shift_left >> n
        } else {
            (shift_left >> n) | (0xffff_ffffu32 << ((32u32-n) as u32))
        }) by(bit_vector);
}
"""
def fixture():
    return ("(module\n"+"\n".join(f'(func (export "{op}") (param i32 i32) (result i32) local.get 0 local.get 1 i32.{op})' for op in OPS)+"\n)\n").encode()

def binding(lib,part,op,index):
    export=f'"{op}"=>Some({index}),';row=f"Func::scalar(2,1,4,Some(f{index})),"
    if lib.count(export)!=1 or lib.count(row)!=1:raise ValueError("unexpected i32 export/FUNC binding")
    m=re.search(r"static FUNCS:&\[Func\]=&\[\n(.*?)\n\];",lib,re.S)
    if not m or m.group(1).splitlines()[index]!=row:raise ValueError("i32 FUNC index differs")
    wrapper=function_parts(lib,f"pub fn export_{op}(&mut self,a0:i32,a1:i32)->Result<i32,Trap>")
    if wrapper[1]!=f"{{let v=self.execute({index},&[a0 as u32 as u64,a1 as u32 as u64,])?;Ok(v[0] as i32)}}":raise ValueError("typed i32 export ABI differs")
    disp=function_parts(part,DISPATCH_SIG.replace("fn f0(",f"fn f{index}(",1))
    leaf=None
    if OPS[op][2]=="leaf":leaf=function_parts(part,LEAF_SIG.replace("fn leaf0(",f"fn leaf{index}(",1))
    return disp,leaf,export,row,digest("".join(wrapper).encode())

def ghost_leaf(op,body):
    prefix=""
    if op in ("or","xor"):
        sym="|" if op=="or" else "^"
        prefix=f"""
let ghost left=x@[0];
let ghost right=x@[1];
proof {{
    assert(((left {sym} right) as u32)==((left as u32) {sym} (right as u32))) by(bit_vector);
}}
"""
    elif op=="rotr":prefix=SHIFT
    a="{"+prefix+body[1:]
    if "{"+a[1+len(prefix):]!=body:raise ValueError("i32 leaf ghost erasure changed actual body")
    return a

def ghost_loop(op,body):
    shift=SHIFT+(SIGNED if op=="shr_s" else "")
    a=replace_once("{"+GHOST+body[1:],"loop{",LOOP)
    a=replace_once(a,"x[2]=",shift+"x[2]=")
    a=replace_once(a,"return Ok(Step::Return);",AFTER_COPY+"return Ok(Step::Return);")
    erased=replace_once(a,LOOP,"loop{")
    erased=replace_once(erased,shift,"");erased=replace_once(erased,AFTER_COPY,"")
    if "{"+erased[1+len(GHOST):]!=body:raise ValueError("i32 loop ghost erasure changed actual body")
    return a

def make(op,index,prefix,disp,leaf,wide):
    instr,expr,shape=OPS[op]
    s=prefix+wide+"\n"+SPEC.replace("@EXPRESSION@",expr)
    sig,body=disp;sig=sig.replace("->Result<Step,Trap>","->(result: Result<Step,Trap>)",1)
    if shape=="leaf":
        lsig,lbody=leaf
        s+=lsig+LEAF_CONTRACT+ghost_leaf(op,lbody)+sig+LEAF_DISPATCH+body
        at_end="final_slots"
    else:
        s+=sig+LOOP_DISPATCH+ghost_loop(op,body)
        at_end="partial_slots"
    bridge=BRIDGE.replace("@INSTR@",instr).replace("@AT_END@",at_end)
    bridge=bridge.replace("wasm_i64_numeric","wasm_i32_numeric").replace("i64_numeric_transition","i32_numeric_transition").replace("I64NumericResult","I32NumericResult")
    bridge=bridge.replace("old(x)@[0],old(x)@[1]","raw_slot_i32(old(x)@[0]),raw_slot_i32(old(x)@[1])")
    bridge=bridge.replace("I32NumericResult::Value(final(x)@[0])","I32NumericResult::Value(final(x)@[0] as u32)")
    bridge=bridge.replace("Value::I64(final(x)@[0])","Value::I32(final(x)@[0] as u32)")
    bridge=bridge.replace("proof {\n        lemma_wasm_i32_numeric","proof {\n        lemma_raw_slot_i32(left);\n        lemma_raw_slot_i32(right);\n        lemma_wasm_i32_numeric")
    bridge=bridge.replace(",left,right);",",raw_slot_i32(left),raw_slot_i32(right));")
    bridge=bridge.replace(",left,right,store);",",raw_slot_i32(left),raw_slot_i32(right),store);")
    bridge=replace_once(bridge,"let result=f0(rt,x,hi,0usize,base);",f"let result=f{index}(rt,x,hi,0usize,base);")
    return s+bridge+"\n}\n"

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--igata-bin",type=pathlib.Path,required=True)
    p.add_argument("--source-proof",type=pathlib.Path,required=True)
    p.add_argument("--verus",type=pathlib.Path,required=True);p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--min-free-bytes",type=int,default=0);p.add_argument("--pause-file",type=pathlib.Path);p.add_argument("--timeout",type=int,default=120)
    a=p.parse_args()
    for n in ("igata_bin","source_proof","verus","output","pause_file"):
        if getattr(a,n) is not None:setattr(a,n,getattr(a,n).resolve())
    out=a.output;out.mkdir(parents=True,exist_ok=False)
    model,crate,artifacts,semantics,source_export,receipt=reused_source(a)
    wat=fixture();(out/"input.wat").write_bytes(wat);guest=out/"guest"
    resource_gate(a,out,"generate actual remaining i32 operators")
    subprocess.run([str(a.igata_bin),"compile",str(out/"input.wat"),"-o",str(guest)],check=True,timeout=a.timeout)
    files=("src/part0.rs","src/runtime.rs","src/lib.rs","Cargo.toml")
    data={n:(guest/n).read_bytes() for n in files}
    part,lib,runtime=[data[n].decode() for n in ("src/part0.rs","src/lib.rs","src/runtime.rs")]
    if list((guest/"src").glob("part*.rs"))!=[guest/"src/part0.rs"] or lib.count("pub const WIDE:bool=false;")!=1:raise RuntimeError("unknown actual i32 emitted layout")
    # Complete generated export and dispatcher inventory, not just a
    # selected convenient leaf.
    _,lookup=function_parts(lib,"fn export(name:&str)->Option<usize>")
    lines=lookup.splitlines()
    if lines[:1]!=["{match name{"] or lines[-1:]!=["_=>None}}"] or set(lines[1:-1])!={f'"{op}"=>Some({i}),' for i,op in enumerate(OPS)} or len(lines[1:-1])!=len(OPS):
        raise RuntimeError("unexpected i32 export set")
    if sorted(map(int,re.findall(r"pub fn f(\d+)\(",part)))!=list(range(len(OPS))):raise RuntimeError("unexpected i32 dispatcher set")
    if sorted(map(int,re.findall(r"fn leaf(\d+)\(",part)))!=[i for i,op in enumerate(OPS) if OPS[op][2]=="leaf"]:raise RuntimeError("unexpected i32 leaf set")
    whole,tail=tick_tail(runtime)
    prefix=RUNTIME_PREFIX.replace("mod wasm_semantics;\nuse wasm_semantics::*;",f"extern crate {crate};\nuse {crate}::wasm_semantics::*;")+"{\n"+tail+"\n}\n"
    e={"status":"prepared_not_verified","scope":"actual seven remaining i32 nontrapping arithmetic dispatchers; exact body ghost erasure, typed ABI and deterministic fuel tail; native runtime/link/polling refinement open",
       "input_wat_sha256":digest(wat),"compiler_sha256":digest(a.igata_bin.read_bytes()),
       "independent_semantics_sha256":semantics,"source_export":source_export,"source_artifacts":artifacts,
       "reused_source_receipt_sha256":receipt,"ordinary_generated_hashes":{n:digest(b) for n,b in data.items()},
       "native_tick_sha256":digest(whole.encode()),"native_tick_tail_sha256":digest(tail.encode()),"operators":{}}
    flags=["--crate-type","lib","--num-threads","1","--no-cheating","--import",f"{crate}={model/(crate+'.vir')}",
           "--extern",f"{crate}={model/('lib'+crate+'.rlib')}"]
    for index,op in enumerate(OPS):
        disp,leaf,export,row,wrapper=binding(lib,part,op,index);case=out/op;case.mkdir()
        if leaf is not None:
            wrong=(disp,(leaf[0],wrong_value(leaf[1])))
        else:wrong=((disp[0],wrong_value(disp[1])),None)
        cases={"positive":(disp,leaf),"wrong_value":wrong,
               "wrong_fuel":((disp[0],replace_once(disp[1],"rt.tick(3)?;","rt.tick(2)?;")),leaf)}
        rec={"index":index,"shape":OPS[op][2],"export":export,"func":row,"typed_wrapper_sha256":wrapper,
            "actual_dispatch_sha256":digest(disp[1].encode()),"actual_leaf_sha256":None if leaf is None else digest(leaf[1].encode()),"candidates":{},"results":{}}
        e["operators"][op]=rec
        expected={"positive":None,"wrong_value":("postcondition not satisfied","ensures final_slots(old(x)@,final(x)@)",1) if leaf is not None else
                    ("invariant not satisfied at end of loop body","partial_slots(entry,x@)",1),
                  "wrong_fuel":("postcondition not satisfied","final(rt).limits.fuel==old(rt).limits.fuel-4",2) if leaf is not None else
                    ("invariant not satisfied at end of loop body","rt.limits.fuel==entry_fuel-3",1)}
        for name,(actual_disp,actual_leaf) in cases.items():
            resource_gate(a,out,op+"/"+name);file=case/(name+".rs")
            source=make(op,index,prefix,actual_disp,actual_leaf,"pub const WIDE:bool=false;")
            file.write_text(source);rec["candidates"][name]=digest(file.read_bytes())
            if any(digest((model/n).read_bytes())!=h for n,h in artifacts.items()):raise RuntimeError("source proof export changed")
            result=verify(a.verus,[*flags,file.name],case,file.with_suffix(".log"),expected[name],a.timeout)
            if name!="positive" and result["verified"]!=rec["results"]["positive"]["verified"]-1:raise RuntimeError("negative failed wrong i32 proof function")
            rec["results"][name]=result;put(out/"evidence.json",e)
    if any((guest/n).read_bytes()!=b for n,b in data.items()):raise RuntimeError("ordinary generated source changed")
    e["verifier_version"]=subprocess.check_output([str(a.verus),"--version"],text=True).strip()
    e["status"]="verified_remaining_i32_nontrapping";put(out/"evidence.json",e);print(json.dumps(e,indent=2))
if __name__=="__main__":main()
