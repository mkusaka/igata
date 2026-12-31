#!/usr/bin/env python3
"""Actual f32/i32 and f64/i64 reinterpret dispatch proof, exact source export."""
from __future__ import annotations
import argparse,json,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from verify_chain import HERE,DISPATCH_SIG,digest,function_parts,replace_once
from verify_control import RUNTIME_PREFIX,tick_tail
from verify_compare_convert import SPEC,CONTRACT,GHOST,LOOP,AFTER_COPY,specialize,resource_gate
from verify_i64 import verify
from verify_typed_scalar import put

OPS={"f32_to_i32":(32,"f32","i32","i32.reinterpret_f32"),"i32_to_f32":(32,"i32","f32","f32.reinterpret_i32"),
     "f64_to_i64":(64,"f64","i64","i64.reinterpret_f64"),"i64_to_f64":(64,"i64","f64","f64.reinterpret_i64")}
CRATE="float_bits_spec"
CORE="float_bits_spec::wasm_atomic_semantics::wasm_table_state::wasm_indirect_calls::wasm_call_semantics::wasm_memory_state::wasm_semantics"

def source_expected(receipt):
    data=json.loads(receipt)
    if data["status"]!="verified_independent_float_bits_projection" or data["positive"]["exit"]!=0 or data["positive"]["errors"]!=0:
        raise RuntimeError("independent historical float source receipt not accepted")
    expected={pathlib.Path(k).name:v["sha256"] for k,v in data["base_sources"].items()}
    expected["wasm_float_bits.rs"]=data["positive"]["sha256"]
    if set(expected)!={"wasm_semantics.rs","wasm_memory_state.rs","wasm_call_semantics.rs","wasm_indirect_calls.rs",
                       "wasm_table_state.rs","wasm_atomic_semantics.rs","wasm_float_bits.rs"}:raise RuntimeError("unexpected independent source modules")
    return data,expected

def source_export(a,out):
    flags=["--crate-type","lib","--num-threads","1","--no-cheating","--multiple-errors","10"]
    if a.source_proof is None:
        model=out/"source-model";model.mkdir()
        receipt=(a.source_dir/"wasm_float_bits_evidence.json").read_bytes()
        historical,source_hashes=source_expected(receipt)
        for name,h in source_hashes.items():
            raw=(a.source_dir/name).read_bytes()
            if digest(raw)!=h:raise RuntimeError("exact source float proof hash differs")
            (model/name).write_bytes(raw)
        (model/"source_receipt.json").write_bytes(receipt)
        resource_gate(a,out,"float independent source export")
        result=verify(a.verus,[*flags,"--crate-name",CRATE,"--export",CRATE+".vir","--compile","-o","lib"+CRATE+".rlib","wasm_float_bits.rs"],
                      model,model/"export.log",None,a.timeout)
    else:
        model=a.source_proof.resolve();receipt=(model/"source_receipt.json").read_bytes();historical,source_hashes=source_expected(receipt)
        if any(digest((model/n).read_bytes())!=h for n,h in source_hashes.items()):raise RuntimeError("reused FloatBits sources changed")
        raw=(model/"export.log").read_bytes();match=re.findall(r"verification results:: (\d+) verified, (\d+) errors",raw.decode())
        # A previous successful real export must have a separately
        # captured zero exit receipt. Solver-version and export hashes
        # remain exact; do not reconstruct success from output alone.
        prior=json.loads((model/"export_receipt.json").read_text())
        if prior["exit"]!=0 or prior["verified"]!=historical["positive"]["verified"] or prior["errors"]!=0 or prior["log_sha256"]!=digest(raw) or match!=[(str(prior["verified"]),"0")]:
            raise RuntimeError("reused float export receipt invalid")
        if any(digest((model/n).read_bytes())!=h for n,h in prior["artifacts"].items()):raise RuntimeError("reused float artifact hash changed")
        result={k:prior[k] for k in ("exit","verified","errors","log_sha256")}
    if result["verified"]!=historical["positive"]["verified"] or result["errors"]!=0 or result["exit"]!=0:
        raise RuntimeError("independent FloatBits exact proof count differs")
    artifacts={n:digest((model/n).read_bytes()) for n in (CRATE+".vir","lib"+CRATE+".rlib")}
    return model,source_hashes,digest(receipt),result,artifacts

def fixture():
    return ("(module\n"+"\n".join(f'(func (export "{name}") (param {p}) (result {r}) local.get 0 {op})'
          for name,(bits,p,r,op) in OPS.items())+"\n)\n").encode()

def bindings(lib,part):
    _,lookup=function_parts(lib,"fn export(name:&str)->Option<usize>")
    lines=lookup.splitlines()
    if lines[:1]!=["{match name{"] or lines[-1:]!=["_=>None}}"] or set(lines[1:-1])!={f'"{op}"=>Some({i}),' for i,op in enumerate(OPS)} or len(lines[1:-1])!=len(OPS):
        raise ValueError("unexpected float reinterpret export inventory")
    m=re.search(r"static FUNCS:&\[Func\]=&\[\n(.*?)\n\];",lib,re.S)
    if not m or len(m.group(1).splitlines())!=len(OPS):raise ValueError("wrong FUNC inventory")
    if sorted(map(int,re.findall(r"pub fn f(\d+)\(",part)))!=list(range(len(OPS))):
        raise ValueError("unexpected actual reinterpret dispatcher inventory")
    rows={}
    for i,(name,(bits,p,r,_)) in enumerate(OPS.items()):
        func=f"Func::scalar(1,1,2,Some(f{i})),"
        if m.group(1).splitlines()[i]!=func or lib.count(func)!=1:raise ValueError("wrong float FUNC binding")
        w=function_parts(lib,f"pub fn export_{name}(&mut self,a0:{p})->Result<{r},Trap>")
        arg="a0.to_bits() as u64" if p.startswith("f") else "a0 as u32 as u64" if bits==32 else "a0 as u64"
        rv=f"v[0] as {r}" if r.startswith("i") else f"{r}::from_bits(v[0] as _)"
        if w[1]!=f"{{let v=self.execute({i},&[{arg},])?;Ok({rv})}}":raise ValueError("typed float export binding differs")
        disp=function_parts(part,DISPATCH_SIG.replace("fn f0(",f"fn f{i}(",1))
        if disp[1].count("rt.tick(2)?;")!=1 or disp[1].count("rt.tick(1)?;")!=1 or len(re.findall(r"x\[1\]=([^;]+);",disp[1]))!=1:
            raise ValueError("unexpected reinterpret dispatcher shape")
        rows[name]=(i,func,digest("".join(w).encode()),disp)
    return rows

BRIDGE="""
pub open spec fn source_input(raw:u64)->FloatOperand {
    @SOURCE_INPUT@
}
pub open spec fn source_output(raw:u64)->FloatOperand {
    @SOURCE_OUTPUT@
}
pub open spec fn wrong_source_input(raw:u64)->FloatOperand {
    @WRONG_SOURCE_INPUT@
}
pub proof fn lemma_source_transition(s:FloatFrame,raw:u64)
    requires s.stack.len()>0,s.stack.last()==source_input(raw),
    ensures float_step(s,@SOURCE_OP@,FloatProfile::Ordinary,None)
        ==FloatTransition::Next(advance_float(s,s.stack.subrange(0,(s.stack.len()-1) as int)
                 .push(source_output(operation_value(seq![raw,0u64]))))),
{
    reveal(float_step);
    lemma_float_raw_roundtrip(@FLOAT_BITS@);
}
pub proof fn reject_incompatible_type(s:FloatFrame,raw:u64)
    requires s.stack.len()>0,s.stack.last()==wrong_source_input(raw),
    ensures float_step(s,@SOURCE_OP@,FloatProfile::Ordinary,None)==FloatTransition::Invalid,
{
    reveal(float_step);
}
pub fn verify_reinterpret(rt:&mut Runtime,x:&mut[u64],hi:&mut[u64],base:usize,Ghost(s):Ghost<FloatFrame>)
    -> (result:Result<Step,Trap>)
    requires old(x)@.len()==2,s.stack.len()>0,s.stack.last()==source_input(old(x)@[0]),
        s.store.core.core==model_store(old(rt)),
    ensures model_store(final(rt))==model_store(old(rt)),final(hi)@==old(hi)@,
        operation_outcome(old(x)@,final(x)@,old(rt).limits.fuel,final(rt).limits.fuel,result),
        old(rt).limits.fuel>=2 ==> float_step(s,@SOURCE_OP@,FloatProfile::Ordinary,None)
          == FloatTransition::Next(advance_float(s,s.stack.subrange(0,(s.stack.len()-1) as int)
                  .push(source_output(final(x)@[1])))),
{
    let ghost raw=x@[0];
    let ghost input=x@;
    let ghost fuel=rt.limits.fuel;
    let ghost store=model_store(rt);
    proof { lemma_source_transition(s,raw); }
    let result=f@ID@(rt,x,hi,0usize,base);
    proof {
        assert(model_store(rt)==store);
        if fuel>=2 {
            assert(x@[1]==operation_value(input));
            assert(operation_value(input)==operation_value(seq![raw,0u64]));
        }
    }
    result
}
"""
def make(name,index,prefix,disp):
    bits,src,dst,_=OPS[name]
    val=lambda typ,raw: f"FloatOperand::Float(FloatBits::F{bits}({raw}{' as u32' if bits==32 else ''}))" if typ.startswith("f") else f"FloatOperand::Int(Value::I{bits}({raw}{' as u32' if bits==32 else ''}))"
    opposite=64 if bits==32 else 32
    wrong=f"FloatOperand::Float(FloatBits::F{opposite}(raw{' as u32' if opposite==32 else ''}))" if src.startswith("f") else f"FloatOperand::Int(Value::I{opposite}(raw{' as u32' if opposite==32 else ''}))"
    opts=dict(slots=2,scratch=1,other="",cost=2,total=3,source_value="before[0] as u32 as u64" if bits==32 else "before[0]",
        source_input=val(src,"raw"),source_output=val(dst,"raw"),wrong_source_input=wrong,
        source_op=f"FloatOp::Reinterpret{'ToInt' if src.startswith('f') else 'FromInt'}(FloatFormat::F{bits})",
        float_bits=f"FloatBits::F{bits}(raw{' as u32' if bits==32 else ''})",id=index)
    sig,body=disp;sig=sig.replace("->Result<Step,Trap>","->(result:Result<Step,Trap>)",1)
    loop=specialize(LOOP,**opts)
    anno=replace_once("{"+GHOST+body[1:],"loop{",loop)
    anno=replace_once(anno,"return Ok(Step::Return);",AFTER_COPY+"return Ok(Step::Return);")
    erased=replace_once(replace_once(anno,loop,"loop{"),AFTER_COPY,"")
    if "{"+erased[1+len(GHOST):]!=body:raise ValueError("actual emitted reinterpret body erasure differs")
    return prefix+"pub const WIDE:bool=false;\n"+specialize(SPEC,**opts)+sig+specialize(CONTRACT,**opts)+anno+specialize(BRIDGE,**opts)+"\n}\n"

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--igata-bin",type=pathlib.Path,required=True);p.add_argument("--verus",type=pathlib.Path,required=True)
    p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--source-dir",type=pathlib.Path,default=HERE);p.add_argument("--source-proof",type=pathlib.Path)
    p.add_argument("--min-free-bytes",type=int,default=0);p.add_argument("--pause-file",type=pathlib.Path);p.add_argument("--timeout",type=int,default=180)
    a=p.parse_args()
    for n in ("igata_bin","verus","output","source_dir","source_proof","pause_file"):
        if getattr(a,n) is not None:setattr(a,n,getattr(a,n).resolve())
    out=a.output;out.mkdir(parents=True,exist_ok=False)
    model,source_hashes,source_receipt,source_result,artifacts=source_export(a,out)
    wat=fixture();(out/"input.wat").write_bytes(wat);guest=out/"guest"
    resource_gate(a,out,"actual float reinterpret generation")
    subprocess.run([str(a.igata_bin),"compile",str(out/"input.wat"),"-o",str(guest)],check=True,timeout=a.timeout)
    files=("src/part0.rs","src/runtime.rs","src/lib.rs","Cargo.toml")
    data={n:(guest/n).read_bytes() for n in files};part,lib,runtime=[data[n].decode() for n in ("src/part0.rs","src/lib.rs","src/runtime.rs")]
    if list((guest/"src").glob("part*.rs"))!=[guest/"src/part0.rs"] or lib.count("pub const WIDE:bool=false;")!=1:
        raise RuntimeError("unsupported float generated layout")
    rows=bindings(lib,part);controls=[]
    for label,l,p in (
       ("extra_dispatcher",lib,part+"\npub fn f999(){}\n"),
       ("wrong_export",replace_once(lib,'"f32_to_i32"=>Some(0),','"f32_to_i32"=>Some(1),'),part),
       ("wrong_target",replace_once(lib,"Func::scalar(1,1,2,Some(f0)),","Func::scalar(1,1,2,Some(f1)),"),part),
       ("wrong_typed_wrapper",replace_once(lib,"self.execute(0,&[a0.to_bits() as u64,])","self.execute(1,&[a0.to_bits() as u64,])"),part)):
        try:bindings(l,p)
        except ValueError:controls.append(label)
        else:raise RuntimeError("altered source mapping accepted")
    whole,tail=tick_tail(runtime)
    prefix=RUNTIME_PREFIX.replace("mod wasm_semantics;\nuse wasm_semantics::*;",
        f"extern crate {CRATE};\nuse {CRATE}::*;\nuse {CORE}::*;")+"{\n"+tail+"\n}\n"
    flags=["--crate-type","lib","--num-threads","1","--no-cheating","--import",f"{CRATE}={model/(CRATE+'.vir')}",
           "--extern",f"{CRATE}={model/('lib'+CRATE+'.rlib')}"]
    e={"status":"prepared_not_verified","scope":"actual four reinterpret dispatchers with typed source FloatBits transition and wrong-width rejection, exact raw result/frame/fuel and core store; native linked execution refinement not asserted",
       "input_wat_sha256":digest(wat),"compiler_sha256":digest(a.igata_bin.read_bytes()),
       "source_hashes":source_hashes,"source_receipt_sha256":source_receipt,"source_export":source_result,"source_artifacts":artifacts,
       "ordinary_generated_hashes":{n:digest(b) for n,b in data.items()},"native_tick_sha256":digest(whole.encode()),
       "native_tick_tail_sha256":digest(tail.encode()),"binding_negative_controls":controls,"operators":{}}
    for name,(index,func,wrapper,disp) in rows.items():
        case=out/name;case.mkdir()
        source_expr=re.findall(r"x\[1\]=([^;]+);",disp[1])[0]
        bodies={"positive":disp,"wrong_value":(disp[0],replace_once(disp[1],f"x[1]={source_expr};",f"x[1]=({source_expr})^1u64;")),
            "wrong_fuel":(disp[0],replace_once(disp[1],"rt.tick(2)?;","rt.tick(1)?;"))}
        row={"index":index,"func":func,"typed_wrapper_sha256":wrapper,"actual_dispatch_sha256":digest(disp[1].encode()),"candidates":{},"results":{}}
        e["operators"][name]=row
        expected={"positive":None,"wrong_value":("invariant not satisfied at end of loop body","partial_slots(entry,x@)",1),
                  "wrong_fuel":("invariant not satisfied at end of loop body","rt.limits.fuel==entry_fuel-2",1)}
        for var,d in bodies.items():
            resource_gate(a,out,name+"/"+var)
            file=case/(var+".rs");file.write_text(make(name,index,prefix,d));row["candidates"][var]=digest(file.read_bytes())
            if any(digest((model/n).read_bytes())!=h for n,h in artifacts.items()):raise RuntimeError("source proof export changed")
            result=verify(a.verus,[*flags,file.name],case,file.with_suffix(".log"),expected[var],a.timeout)
            if var!="positive" and result["verified"]!=row["results"]["positive"]["verified"]-1:raise RuntimeError("negative failed wrong function")
            row["results"][var]=result;put(out/"evidence.json",e)
    if any((guest/n).read_bytes()!=b for n,b in data.items()):raise RuntimeError("ordinary guest mutated")
    e["status"]="verified_actual_float_reinterpret";e["verifier_version"]=subprocess.check_output([str(a.verus),"--version"],text=True).strip();put(out/"evidence.json",e)
if __name__=="__main__":main()
