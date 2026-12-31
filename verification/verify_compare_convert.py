#!/usr/bin/env python3
"""Verify the exact emitted comparison/conversion functions of one guest.

One actual ordinary module contains all fixture exports. Verify the mapping
from each Wasm export to its generated FUNCS row and fN, then overlay exact
dispatcher bodies with type-directed contracts and erased ghost proofs.
"""
from __future__ import annotations
import argparse,json,pathlib,re,subprocess,sys,time,shutil
sys.dont_write_bytecode=True
from verify_chain import HERE,DISPATCH_SIG,digest,function_parts,replace_once
from verify_i64 import native_prefix,verify

OPS={}
for bits in (32,64):
    for op in ("eq","ne","lt_s","lt_u","gt_s","gt_u","le_s","le_u","ge_s","ge_u"):
        OPS[f"i{bits}_{op}"]=(f"i{bits}.{op}",bits,32,2,f"I{bits}"+''.join(x.capitalize() for x in op.split('_')),
            "signed_compare" if op.endswith("_s") else "compare",None)
OPS.update({
 "i32_eqz":("i32.eqz",32,32,1,"I32Eqz","unary",None),
 "i64_eqz":("i64.eqz",64,32,1,"I64Eqz","unary",None),
 "i32_wrap_i64":("i32.wrap_i64",64,32,1,"I32WrapI64","wrap",None),
 "i64_extend_i32_s":("i64.extend_i32_s",32,64,1,"I64ExtendI32S","signed_extend",32),
 "i64_extend_i32_u":("i64.extend_i32_u",32,64,1,"I64ExtendI32U","unary",None),
})
for bits,narrow in ((32,8),(32,16),(64,8),(64,16),(64,32)):
    OPS[f"i{bits}_extend{narrow}_s"]=(f"i{bits}.extend{narrow}_s",bits,bits,1,f"I{bits}Extend{narrow}S","signed_extend",narrow)

def fixture():
    rows=[]
    for name,(wasm,bits,out,arity,_,_,_) in OPS.items():
        params=" ".join([f"i{bits}"]*arity)
        local=" ".join(f"local.get {i}" for i in range(arity))
        rows.append(f'(func (export "{name}") (param {params}) (result i{out}) {local} {wasm})')
    return ("(module\n"+"\n".join(rows)+"\n)\n").encode()

def specialize(s,**kw):
    for k,v in kw.items():s=s.replace(f"@{k.upper()}@",str(v))
    if re.search(r"@[A-Z_]+@",s):raise ValueError("unresolved proof template")
    return s

SIGNED_DECODE="""
proof fn lemma_signed_decode(x:u@BITS@)
    ensures ((x as i@BITS@) as int)==signed_i@BITS@(x),
{
    if x < @SIGN@u@BITS@ {
        assert(x < @SIGN@u@BITS@ ==> ((x as i@BITS@) as i@WIDE@)==x as i@WIDE@) by(bit_vector);
    } else {
        assert(x >= @SIGN@u@BITS@ ==> ((x as i@BITS@) as i@WIDE@)==(((x as i@WIDE@)-@MOD@i@WIDE@) as i@WIDE@)) by(bit_vector);
    }
}
"""
EXTEND_LEMMAS="""
proof fn lemma_target_mod_negative(v:int) by(nonlinear_arith)
    requires -@SIGNSRC@ <= v, v<0,
    ensures v%@MODOUT@ == v+@MODOUT@,
{}
proof fn lemma_target_mod_positive(v:int) by(nonlinear_arith)
    requires 0 <= v, v<@SIGNSRC@,
    ensures v%@MODOUT@ == v,
{}
"""

COMPARE_GHOST="""
proof {
    let left=entry[0];
    let right=entry[1];
    lemma_signed_decode(left as u@BITS@);
    lemma_signed_decode(right as u@BITS@);
    assert((left as i@BITS@)==((left as u@BITS@) as i@BITS@)) by(bit_vector);
    assert((right as i@BITS@)==((right as u@BITS@) as i@BITS@)) by(bit_vector);
}
"""
EXTEND_GHOST="""
proof {
    let raw=entry[0];
    let value=raw as u@BITS@;
    let low=value as u@NARROW@;
    assert((raw as u@NARROW@)==((raw as u@BITS@) as u@NARROW@)) by(bit_vector);
    @LOW_FACT@
    let decoded=@DECODED@;
    if low < @SIGNSRC@u@NARROW@ {
        assert(decoded==low as int);
        assert((raw as u@NARROW@)<@SIGNSRC@u@NARROW@ ==> (raw as i@NARROW@ as u@OUT@ as u64)==(raw as u@NARROW@ as u64)) by(bit_vector);
        lemma_target_mod_positive(decoded);
    } else {
        assert(decoded==low as int-@MODSRC@);
        assert((raw as u@NARROW@)>=@SIGNSRC@u@NARROW@ ==> (raw as i@NARROW@ as u@OUT@ as u64)==(((raw as u@NARROW@ as u64)+@FILL@u64) as u64)) by(bit_vector);
        lemma_target_mod_negative(decoded);
    }
    assert((raw as i@NARROW@ as u@OUT@ as u64)==((decoded%@MODOUT@) as u@OUT@ as u64));
}
"""

def ghost(op):
    wasm,bits,out,arity,instr,kind,narrow=OPS[op]
    if kind=="signed_compare":
        return specialize(SIGNED_DECODE,bits=bits,sign=2**(bits-1),wide=2*bits,mod=2**bits),specialize(COMPARE_GHOST,bits=bits)
    if kind=="wrap":
        return "", "proof { lemma_raw_slot_i32(entry[0]); }\n"
    if kind=="signed_extend":
        low_fact="assert(low==value);" if bits==narrow else (
            f"assert(((value as u{narrow}) as u{bits}) == value % {2**narrow}u{bits}) by(bit_vector);\n"
            f"    assert(low as int==(value as int)%{2**narrow});")
        decoded="signed_i32(value)" if instr=="I64ExtendI32S" else f"signed_low(value as int,{2**narrow})"
        return specialize(EXTEND_LEMMAS,signsrc=2**(narrow-1),modout=2**out),specialize(EXTEND_GHOST,
            bits=bits,narrow=narrow,out=out,signsrc=2**(narrow-1),modsrc=2**narrow,modout=2**out,
            fill=2**out-2**narrow,decoded=decoded,low_fact=low_fact)
    return "",""

def source_expr(op,where):
    _,bits,out,arity,instr,_,_=OPS[op]
    def value(x):return f"Value::I{bits}({x}"+(" as u32" if bits==32 else "")+")"
    return (f"Instr::{instr},"+value(f"{where}[0]")+(","+value(f"{where}[1]") if arity==2 else ""))

SPEC="""
pub open spec fn operation_value(before:Seq<u64>)->u64 {
    @SOURCE_VALUE@
}
pub open spec fn partial_slots(before:Seq<u64>,after:Seq<u64>)->bool {
    after.len()==@SLOTS@ && after[0]==before[0] && after[@SCRATCH@]==operation_value(before)
    @OTHER@
}
pub open spec fn final_slots(before:Seq<u64>,after:Seq<u64>)->bool {
    after.len()==@SLOTS@ && after[0]==operation_value(before) && after[@SCRATCH@]==operation_value(before)
    @OTHER@
}
pub open spec fn operation_outcome(before:Seq<u64>,after:Seq<u64>,fuel:u64,remaining:u64,result:Result<Step,Trap>)->bool {
    if fuel<@COST@ {
        result==Err(Trap::FuelExhausted) && remaining==fuel && after==before
    } else if fuel==@COST@ {
        result==Err(Trap::FuelExhausted) && remaining==0 && partial_slots(before,after)
    } else {
        result==Ok(Step::Return) && remaining==fuel-@TOTAL@ && final_slots(before,after)
    }
}
"""
CONTRACT="""
    requires old(x)@.len()==@SLOTS@, pc==0,
    ensures
        final(hi)@==old(hi)@, final(rt).memory@==old(rt).memory@,
        final(rt).globals@==old(rt).globals@,
        operation_outcome(old(x)@,final(x)@,old(rt).limits.fuel,
            final(rt).limits.fuel,result),
"""
GHOST="""
let ghost entry=x@;
let ghost entry_hi=hi@;
let ghost entry_fuel=rt.limits.fuel;
let ghost entry_memory=rt.memory@;
let ghost entry_globals=rt.globals@;
"""
LOOP="""loop
    invariant
        entry==old(x)@, entry_hi==old(hi)@, entry_fuel==old(rt).limits.fuel,
        entry_memory==old(rt).memory@, entry_globals==old(rt).globals@,
        entry.len()==@SLOTS@, x@.len()==@SLOTS@, hi@==entry_hi,
        rt.memory@==entry_memory, rt.globals@==entry_globals,
        pc==0 || pc==@COST@,
        if pc==0 { x@==entry && rt.limits.fuel==entry_fuel }
        else { entry_fuel>=@COST@ && rt.limits.fuel==entry_fuel-@COST@
            && partial_slots(entry,x@) },
    decreases if pc==0 {1nat} else {0nat},
{"""
AFTER_COPY="""
proof { assert(final_slots(entry,x@)); }
"""
BRIDGE="""
pub fn verify_operation(rt:&mut Runtime,x:&mut[u64],hi:&mut[u64],base:usize)
    -> (result:Result<Step,Trap>)
    requires old(x)@.len()==@SLOTS@,
    ensures
        model_store(final(rt))==model_store(old(rt)), final(hi)@==old(hi)@,
        operation_outcome(old(x)@,final(x)@,old(rt).limits.fuel,
            final(rt).limits.fuel,result),
        @SOURCE_RESULT@ == @EXPECTED_SOURCE_RESULT@,
        @SOURCE_TRANSITION@ == Transition::Return(seq![Value::I@OUT@(operation_value(old(x)@) as u@OUT@)],model_store(final(rt))),
{
    let ghost input=x@;
    let ghost store=model_store(rt);
    proof {
        @SOURCE_LEMMA@;
        @TRANSITION_LEMMA@;
    }
    let result=f@ID@(rt,x,hi,0usize,base);
    proof { assert(model_store(rt)==store); }
    result
}
"""
def make_overlay(op,index,prefix,disp,wide):
    _,bits,out,arity,_,_,_=OPS[op]
    slots=2*arity;cost=arity+1
    kw=dict(slots=slots,scratch=arity,other="&& after[1]==before[1] && after[3]==before[3]" if arity==2 else "",
        cost=cost,total=cost+1,id=index,out=out)
    expr=source_expr(op,"before")
    if arity==2:
        source_value=f"match integer_compare_result({expr}) {{ Some(v)=>v as u64, None=>0u64 }}"
        expected=f"Some(operation_value(old(x)@) as u32)"
        kind="compare"
    else:
        source_value=f"match integer_unary_result({expr}) {{ Some(Value::I{out}(v))=>v as u64, _=>0u64 }}"
        expected=f"Some(Value::I{out}(operation_value(old(x)@) as u{out}))"
        kind="unary"
    kw.update(source_value=source_value,expected_source_result=expected,
        source_result=f"wasm_integer_{kind}({source_expr(op,'old(x)@')})",
        source_transition=f"integer_{kind}_transition({source_expr(op,'old(x)@')},model_store(old(rt)))",
        source_lemma=f"lemma_wasm_integer_{kind}({source_expr(op,'input')})",
        transition_lemma=f"lemma_integer_{kind}_transition({source_expr(op,'input')},store)")
    signature,body=disp
    signature=signature.replace("->Result<Step,Trap>","->(result:Result<Step,Trap>)",1)
    lemmas,ghost_proof=ghost(op)
    loop=specialize(LOOP,**kw)
    annotated=replace_once("{"+GHOST+body[1:],"loop{",loop)
    if ghost_proof:annotated=replace_once(annotated,f"x[{arity}]=",ghost_proof+f"x[{arity}]=")
    annotated=replace_once(annotated,"return Ok(Step::Return);",AFTER_COPY+"return Ok(Step::Return);")
    erased=replace_once(replace_once(annotated,loop,"loop{"),AFTER_COPY,"")
    if ghost_proof:erased=replace_once(erased,ghost_proof,"")
    if "{"+erased[1+len(GHOST):]!=body:raise ValueError("ghost erasure differs from actual function")
    return prefix+wide+"\n"+lemmas+specialize(SPEC,**kw)+signature+specialize(CONTRACT,**kw)+annotated+specialize(BRIDGE,**kw)+"\n}\n"

def binding(lib,part,op,index):
    _,_,_,arity,_,_,_=OPS[op]
    export=f'"{op}"=>Some({index}),'
    func=f"Func::scalar({arity},1,{2*arity},Some(f{index})),"
    if lib.count(export)!=1 or lib.count(func)!=1:raise ValueError("unexpected export or FUNCS mapping")
    m=re.search(r"static FUNCS:&\[Func\]=&\[\n(.*?)\n\];",lib,re.S)
    if not m or m.group(1).splitlines()[index]!=func:raise ValueError("FUNC index mismatched")
    sig=DISPATCH_SIG.replace("fn f0(","fn f"+str(index)+"(",1)
    d=function_parts(part,sig)
    return d,export,func

def mutate(d,arity):
    signature,body=d
    matches=re.findall(rf"x\[{arity}\]=([^;]+);",body)
    if len(matches)!=1:raise ValueError("actual operation assignment shape changed")
    return (signature,replace_once(body,f"x[{arity}]={matches[0]};",f"x[{arity}]=({matches[0]}) ^ 1u64;"))

def resource_gate(args,out,phase):
    if args.min_free_bytes and shutil.disk_usage(out).free<args.min_free_bytes:
        raise RuntimeError("safe local disk reservation reached before "+phase)
    if args.pause_file is not None and args.pause_file.exists():
        log=out/"pause-state.json"
        log.write_text(json.dumps({"state":"paused_between_solver_processes","phase":phase})+"\n")
        print("paused between solver processes at "+phase,flush=True)
        deadline=time.monotonic()+180
        while args.pause_file.exists():
            if time.monotonic()>deadline:raise RuntimeError("resource pause exceeded explicit limit")
            time.sleep(.25)
        log.write_text(json.dumps({"state":"resumed","phase":phase})+"\n")
        print("resumed "+phase,flush=True)
    if args.min_free_bytes and shutil.disk_usage(out).free<args.min_free_bytes:
        raise RuntimeError("safe local disk reservation reached before "+phase)

def run(args):
    out=args.output.resolve();out.mkdir(parents=True,exist_ok=False)
    resource_gate(args,out,"source export")
    producer=out/"source-model";producer.mkdir()
    semantics=args.semantics.read_bytes();(producer/"wasm_semantics.rs").write_bytes(semantics)
    flags=["--crate-type","lib","--num-threads","1","--no-cheating"]
    exported=verify(args.verus,[*flags,"--crate-name","wasm_semantics","--export","wasm_semantics.vir",
        "--compile","-o","libwasm_semantics.rlib","wasm_semantics.rs"],producer,producer/"export.log",None,args.timeout)
    exports={n:digest((producer/n).read_bytes()) for n in ("wasm_semantics.vir","libwasm_semantics.rlib")}
    wat=fixture();(out/"input.wat").write_bytes(wat)
    guest=out/"guest";subprocess.run([str(args.igata_bin),"compile",str(out/"input.wat"),"-o",str(guest)],check=True,timeout=args.timeout)
    paths={n:guest/n for n in ("src/part0.rs","src/runtime.rs","src/lib.rs","Cargo.toml")}
    data={n:p.read_bytes() for n,p in paths.items()}
    lib=data["src/lib.rs"].decode();runtime=data["src/runtime.rs"].decode();part=data["src/part0.rs"].decode()
    if list((guest/"src").glob("part*.rs")) != [guest/"src/part0.rs"]:raise ValueError("unsupported combined part layout")
    wide=re.findall(r"pub const WIDE:bool=false;",lib)
    if len(wide)!=1:raise ValueError("unsupported wide mode")
    prefix,tick_whole,tick_body=native_prefix(runtime)
    evidence={"scope":"one combined actual emitted guest, named compare/unary fixed fixtures and binding to fN, exact annotated dispatcher, deterministic native tick tail; native polling/link/host/Wasm compiler refinement remain separate",
        "independent_semantics_sha256":digest(semantics),"source_semantics_export":exported,"source_semantics_artifacts":exports,
        "compiler_sha256":digest(args.igata_bin.read_bytes()),"verifier_version":subprocess.check_output([str(args.verus),"--version"],text=True).strip(),
        "input_wat_sha256":digest(wat),"part_sha256":digest(data["src/part0.rs"]),"runtime_sha256":digest(data["src/runtime.rs"]),
        "lib_sha256":digest(data["src/lib.rs"]),"manifest_sha256":digest(data["Cargo.toml"]),
        "native_tick_sha256":digest(tick_whole.encode()),"native_tick_tail_sha256":digest(tick_body.encode()),"operators":{}}
    for index,op in enumerate(OPS):
        d,export,func=binding(lib,part,op,index)
        if op not in args.op:continue
        arity=OPS[op][3]
        case=out/op;case.mkdir()
        candidates={"positive":(d,None),
            "wrong_value":(mutate(d,arity),("invariant not satisfied at end of loop body","partial_slots(entry,x@)",1)),
            "wrong_fuel":((d[0],replace_once(d[1],"rt.tick(1)?;","rt.tick(0)?;")),("postcondition not satisfied","operation_outcome(old(x)@,final(x)@,old(rt).limits.fuel",2))}
        results={}
        for name,(disp,expected) in candidates.items():
            resource_gate(args,out,op+"/"+name)
            if any(digest((producer/n).read_bytes())!=h for n,h in exports.items()):raise RuntimeError("verified source export changed")
            file=case/f"{name}.rs";file.write_text(make_overlay(op,index,prefix,disp,wide[0]))
            results[name]=verify(args.verus,[*flags,"--import",f"wasm_semantics={producer/'wasm_semantics.vir'}",
                "--extern",f"wasm_semantics={producer/'libwasm_semantics.rlib'}",file.name],case,file.with_suffix(".log"),expected,args.timeout)
            if name!="positive" and results[name]["verified"]!=results["positive"]["verified"]-1:
                raise RuntimeError("negative not exact one failed proof function")
        evidence["operators"][op]={"index":index,"export":export,"func":func,"actual_dispatch_sha256":digest(d[1].encode()),"results":results}
        (out/"evidence.json").write_text(json.dumps(evidence,indent=2)+"\n")
    if any(paths[n].read_bytes()!=b for n,b in data.items()):raise RuntimeError("ordinary combined artifact changed")
    print(json.dumps(evidence,indent=2))

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--igata-bin",type=pathlib.Path,required=True)
    p.add_argument("--verus",type=pathlib.Path,required=True)
    p.add_argument("--semantics",type=pathlib.Path,default=HERE/"wasm_semantics.rs")
    p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--op",nargs="+",choices=OPS,default=list(OPS))
    p.add_argument("--timeout",type=int,default=120)
    p.add_argument("--pause-file",type=pathlib.Path,help="optional local resource coordinator pause marker, checked only between solver invocations")
    p.add_argument("--min-free-bytes",type=int,default=0,help="optional local disk reservation before solver invocations")
    a=p.parse_args()
    if a.pause_file is not None:a.pause_file=a.pause_file.resolve()
    a.igata_bin=a.igata_bin.resolve(strict=True);a.verus=a.verus.resolve(strict=True);a.semantics=a.semantics.resolve(strict=True)
    run(a)
if __name__=="__main__":main()
