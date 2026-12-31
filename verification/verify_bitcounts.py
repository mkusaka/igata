#!/usr/bin/env python3
"""Verify the actual six emitted integer bit-count dispatchers."""
from __future__ import annotations
import argparse,json,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from verify_chain import DISPATCH_SIG,digest,function_parts,replace_once
from verify_control import RUNTIME_PREFIX,tick_tail
from verify_i64 import verify
from verify_compare_convert import SPEC,CONTRACT,GHOST,LOOP,AFTER_COPY,BRIDGE,specialize,resource_gate,mutate
from verify_typed_store import reused_source
from verify_typed_scalar import put
HERE=pathlib.Path(__file__).resolve().parent
OPS={f"i{w}_{op}":(w,op,m) for w in (32,64) for op,m in
     (("clz","leading_zeros"),("ctz","trailing_zeros"),("popcnt","count_ones"))}
NAMES=("positive","wrong_value","wrong_fuel")
FILES=("src/part0.rs","src/runtime.rs","src/lib.rs","Cargo.toml")

def fixture():
    return ("(module\n"+"".join(f'(func (export "{name}") (param i{w}) (result i{w}) local.get 0 i{w}.{op})\n' for name,(w,op,_) in OPS.items())+")\n").encode()

def bindings(lib,part):
    _,lookup=function_parts(lib,"fn export(name:&str)->Option<usize>")
    lines=lookup.splitlines()
    if lines[:1]!=["{match name{"] or lines[-1:]!=["_=>None}}"] or set(lines[1:-1])!={f'"{op}"=>Some({i}),' for i,op in enumerate(OPS)} or len(lines[1:-1])!=len(OPS):
        raise ValueError("unexpected bitcount export inventory")
    m=re.search(r"static FUNCS:&\[Func\]=&\[\n(.*?)\n\];",lib,re.S)
    if not m or len(m.group(1).splitlines())!=len(OPS):raise ValueError("unexpected bitcount FUNC inventory")
    if sorted(map(int,re.findall(r"pub fn f(\d+)\(",part)))!=list(range(len(OPS))):raise ValueError("unexpected bitcount dispatcher inventory")
    rows={}
    for i,(name,(w,op,method)) in enumerate(OPS.items()):
        func=f"Func::scalar(1,1,2,Some(f{i})),"
        if m.group(1).splitlines()[i]!=func or lib.count(func)!=1:raise ValueError("wrong bitcount FUNC binding")
        wrapper=function_parts(lib,f"pub fn export_{name}(&mut self,a0:i{w})->Result<i{w},Trap>")
        raw="a0 as u32 as u64" if w==32 else "a0 as u64"
        if wrapper[1]!=f"{{let v=self.execute({i},&[{raw},])?;Ok(v[0] as i{w})}}":raise ValueError("wrong typed bitcount wrapper")
        d=function_parts(part,DISPATCH_SIG.replace("fn f0(",f"fn f{i}(",1))
        if d[1].count(f"x[1]=(x[0] as u{w}).{method}() as u64;")!=1 or d[1].count("rt.tick(2)?;")!=1 or d[1].count("rt.tick(1)?;")!=1:
            raise ValueError("unknown actual bitcount dispatcher")
        rows[name]=(i,func,digest("".join(wrapper).encode()),d)
    return rows

def make(name,i,prefix,d,helper):
    w,op,_=OPS[name];instr=f"I{w}"+op.capitalize()
    def arg(where):return f"Instr::{instr},Value::I{w}({where}[0] as u{w})"
    # The independent source evaluator defines count recursively over the source
    # width. The pinned vstd intrinsic specification is bridged by inductive
    # uniqueness/population proofs, not by an unproved premise.
    kw=dict(slots=2,scratch=1,other="",cost=2,total=3,id=i,out=w,
        source_value=f"match integer_unary_result({arg('before')}) {{ Some(Value::I{w}(v))=>v as u64, _=>0u64 }}",
        expected_source_result=f"Some(Value::I{w}(operation_value(old(x)@) as u{w}))",
        source_result=f"wasm_integer_unary({arg('old(x)@')})",
        source_transition=f"integer_unary_transition({arg('old(x)@')},model_store(old(rt)))",
        source_lemma=f"lemma_wasm_integer_unary({arg('input')})",
        transition_lemma=f"lemma_integer_unary_transition({arg('input')},store)")
    signature,body=d;signature=signature.replace("->Result<Step,Trap>","->(result:Result<Step,Trap>)",1)
    hints=f"proof {{ {op}{w}(entry[0] as u{w}); lemma_bit_counts_bound((entry[0] as u{w}) as u64,{w}); }}\n"
    loop=specialize(LOOP,**kw)
    annotated=replace_once("{"+GHOST+body[1:],"loop{",loop)
    annotated=replace_once(annotated,"x[1]=",hints+"x[1]=")
    annotated=replace_once(annotated,"return Ok(Step::Return);",AFTER_COPY+"return Ok(Step::Return);")
    erased=replace_once(replace_once(replace_once(annotated,loop,"loop{"),hints,""),AFTER_COPY,"")
    if "{"+erased[1+len(GHOST):]!=body:raise ValueError("bitcount ghost erasure differs")
    return prefix+"pub const WIDE:bool=false;\n"+helper+specialize(SPEC,**kw)+signature+specialize(CONTRACT,**kw)+annotated+specialize(BRIDGE,**kw)+"\n}\n"

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--igata-bin",type=pathlib.Path,required=True);p.add_argument("--source-proof",type=pathlib.Path,required=True)
    p.add_argument("--verus",type=pathlib.Path,required=True);p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--min-free-bytes",type=int,default=0);p.add_argument("--pause-file",type=pathlib.Path);p.add_argument("--timeout",type=int,default=120)
    p.add_argument("--op",nargs="+",choices=OPS,default=list(OPS));a=p.parse_args()
    for k in ("igata_bin","source_proof","verus","output","pause_file"):
        if getattr(a,k) is not None:setattr(a,k,getattr(a,k).resolve())
    if len(set(a.op))!=len(a.op):raise ValueError("duplicate bitcount operation selection")
    out=a.output;out.mkdir(parents=True,exist_ok=False)
    model,crate,artifacts,semantics,source_export,receipt=reused_source(a)
    wat=fixture();(out/"input.wat").write_bytes(wat);guest=out/"guest";resource_gate(a,out,"actual bitcount guest generation")
    subprocess.run([str(a.igata_bin),"compile",str(out/"input.wat"),"-o",str(guest)],check=True,timeout=a.timeout)
    data={n:(guest/n).read_bytes() for n in FILES};part,lib,runtime=[data[n].decode() for n in ("src/part0.rs","src/lib.rs","src/runtime.rs")]
    if list((guest/"src").glob("part*.rs"))!=[guest/"src/part0.rs"] or lib.count("pub const WIDE:bool=false;")!=1:raise ValueError("unsupported bitcount guest layout")
    bound=bindings(lib,part);whole,tail=tick_tail(runtime)
    prefix=RUNTIME_PREFIX.replace("mod wasm_semantics;\nuse wasm_semantics::*;",f"extern crate {crate};\nuse {crate}::wasm_semantics::*;\nuse vstd::std_specs::bits::*;\nuse vstd::bits::nat_count_ones;")+"{\n"+tail+"\n}\n"
    helper=(HERE/"bitcount_bridge.rs.in").read_text()
    e={"status":"prepared_not_verified","scope":"six actual emitted fixed unary integer bitcount exports: exact dispatcher and typed wrapper binding, independently specified Wasm scan, vstd intrinsic bridge, deterministic native tick tail and modeled store frame; native polling/link/whole compiler refinement open",
       "input_wat_sha256":digest(wat),"compiler_sha256":digest(a.igata_bin.read_bytes()),"ordinary_generated_hashes":{n:digest(b) for n,b in data.items()},
       "independent_semantics_sha256":semantics,"source_export":source_export,"source_artifacts":artifacts,"reused_source_receipt_sha256":receipt,
       "bridge_helper_sha256":digest(helper.encode()),"native_tick_sha256":digest(whole.encode()),"native_tick_tail_sha256":digest(tail.encode()),"operators":{}}
    flags=["--crate-type","lib","--num-threads","1","--no-cheating","--import",f"{crate}={model/(crate+'.vir')}","--extern",f"{crate}={model/('lib'+crate+'.rlib')}"]
    for name in a.op:
        i,func,wrapper,d=bound[name];case=out/name;case.mkdir()
        candidates={"positive":d,"wrong_value":mutate(d,1),"wrong_fuel":(d[0],replace_once(d[1],"rt.tick(2)?;","rt.tick(1)?;"))}
        expected={"positive":None,"wrong_value":("invariant not satisfied at end of loop body","partial_slots(entry,x@)",1),
            "wrong_fuel":("invariant not satisfied at end of loop body","rt.limits.fuel==entry_fuel-2",1)}
        row={"index":i,"func":func,"typed_wrapper_sha256":wrapper,"actual_dispatch_sha256":digest(d[1].encode()),"candidates":{},"results":{}}
        e["operators"][name]=row;put(out/"evidence.json",e)
        for n,body in candidates.items():
            resource_gate(a,out,name+"/"+n)
            if any(digest((model/file).read_bytes())!=h for file,h in artifacts.items()):raise RuntimeError("source proof artifact changed")
            file=case/(n+".rs");file.write_text(make(name,i,prefix,body,helper));row["candidates"][n]=digest(file.read_bytes())
            result=verify(a.verus,[*flags,file.name],case,file.with_suffix(".log"),expected[n],a.timeout)
            if n!="positive" and result["verified"]!=row["results"]["positive"]["verified"]-1:raise RuntimeError("bitcount mutant unexpected proof count")
            row["results"][n]=result;put(out/"evidence.json",e)
    if any((guest/n).read_bytes()!=b for n,b in data.items()):raise RuntimeError("ordinary guest source changed")
    e["status"]="verified_actual_bitcounts" if set(a.op)==set(OPS) else "verified_selected_bitcounts";put(out/"evidence.json",e)
    print(json.dumps(e,separators=(",",":")),flush=True)
if __name__=="__main__":main()
