#!/usr/bin/env python3
"""Verify actual emitted nontrapping i64 arithmetic with exported source semantics.

The independent Wasm model is verified/exported once, then imported by
independent actual-artifact proof cases. No ordinary Cargo dependencies.
"""
from __future__ import annotations
import argparse,json,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from verify_chain import HERE,LEAF_SIG,DISPATCH_SIG,digest,function_parts,replace_once
from verify_control import RUNTIME_PREFIX,tick_tail
from verify_i32 import wrong_value

OPS={
    "add":("I64Add","i64_add(left,right)","leaf"),
    "sub":("I64Sub","i64_sub(left,right)","leaf"),
    "mul":("I64Mul","i64_mul(left,right)","leaf"),
    "and":("I64And","i64_and(left,right)","leaf"),
    "or":("I64Or","left | right","leaf"),
    "xor":("I64Xor","left ^ right","leaf"),
    "rotl":("I64Rotl","i64_rotl(left,right)","leaf"),
    "rotr":("I64Rotr","i64_rotr(left,right)","leaf"),
    "shl":("I64Shl","i64_shl(left,right)","loop"),
    "shr_u":("I64ShrU","i64_shr_u(left,right)","loop"),
    "shr_s":("I64ShrS","i64_shr_s(left,right)","loop"),
}
SPEC="""
pub open spec fn binary_value(left:u64,right:u64)->u64 { @EXPRESSION@ }
pub open spec fn final_slots(before:Seq<u64>,after:Seq<u64>)->bool {
    after.len()==4 && after[0]==binary_value(before[0],before[1])
        && after[1]==before[1] && after[2]==binary_value(before[0],before[1])
        && after[3]==before[3]
}
pub open spec fn partial_slots(before:Seq<u64>,after:Seq<u64>)->bool {
    after.len()==4 && after[0]==before[0] && after[1]==before[1]
        && after[2]==binary_value(before[0],before[1]) && after[3]==before[3]
}
"""
LEAF_CONTRACT="""
    requires old(x)@.len()==4,
    ensures final_slots(old(x)@,final(x)@),
"""
LEAF_DISPATCH="""
    ensures
        final(hi)@==old(hi)@, final(rt).memory@==old(rt).memory@,
        final(rt).globals@==old(rt).globals@,
        if old(x)@.len()!=4 {
            result==Err(Trap::StackOverflow) && final(x)@==old(x)@
                && final(rt).limits.fuel==old(rt).limits.fuel
        } else if pc!=0 {
            result==Err(Trap::Unreachable) && final(x)@==old(x)@
                && final(rt).limits.fuel==old(rt).limits.fuel
        } else if old(rt).limits.fuel<3 {
            result==Err(Trap::FuelExhausted) && final(x)@==old(x)@
                && final(rt).limits.fuel==old(rt).limits.fuel
        } else if old(rt).limits.fuel==3 {
            result==Err(Trap::FuelExhausted) && final_slots(old(x)@,final(x)@)
                && final(rt).limits.fuel==0
        } else {
            result==Ok(Step::Return) && final_slots(old(x)@,final(x)@)
                && final(rt).limits.fuel==old(rt).limits.fuel-4
        },
"""
LOOP_DISPATCH="""
    requires old(x)@.len()==4, pc==0,
    ensures
        final(hi)@==old(hi)@, final(rt).memory@==old(rt).memory@,
        final(rt).globals@==old(rt).globals@,
        if old(rt).limits.fuel<3 {
            result==Err(Trap::FuelExhausted) && final(x)@==old(x)@
                && final(rt).limits.fuel==old(rt).limits.fuel
        } else if old(rt).limits.fuel==3 {
            result==Err(Trap::FuelExhausted) && partial_slots(old(x)@,final(x)@)
                && final(rt).limits.fuel==0
        } else {
            result==Ok(Step::Return) && final_slots(old(x)@,final(x)@)
                && final(rt).limits.fuel==old(rt).limits.fuel-4
        },
"""
BRIDGE="""
pub fn verify_binary(rt:&mut Runtime,x:&mut[u64],hi:&mut[u64],base:usize)
    -> (result:Result<Step,Trap>)
    requires old(x)@.len()==4,
    ensures
        model_store(final(rt))==model_store(old(rt)),
        final(hi)@==old(hi)@,
        if old(rt).limits.fuel<3 {
            result==Err(Trap::FuelExhausted) && final(x)@==old(x)@
                && final(rt).limits.fuel==old(rt).limits.fuel
        } else if old(rt).limits.fuel==3 {
            result==Err(Trap::FuelExhausted) && @AT_END@(old(x)@,final(x)@)
                && final(rt).limits.fuel==0
        } else {
            result==Ok(Step::Return) && final_slots(old(x)@,final(x)@)
                && final(rt).limits.fuel==old(rt).limits.fuel-4
                && wasm_i64_numeric(Instr::@INSTR@,old(x)@[0],old(x)@[1])
                    == I64NumericResult::Value(final(x)@[0])
                && i64_numeric_transition(Instr::@INSTR@,old(x)@[0],old(x)@[1],
                    model_store(old(rt)))
                    == Transition::Return(seq![Value::I64(final(x)@[0])],model_store(final(rt)))
        },
{
    let ghost left=x@[0];
    let ghost right=x@[1];
    let ghost store=model_store(rt);
    proof {
        lemma_wasm_i64_numeric(Instr::@INSTR@,left,right);
        lemma_i64_numeric_transition(Instr::@INSTR@,left,right,store);
    }
    let result=f0(rt,x,hi,0usize,base);
    proof { assert(model_store(rt)==store); }
    result
}
"""
SHIFT_GHOST="""
let ghost shift_left=x@[0];
let ghost shift_right=x@[1];
proof {
    assert(((shift_right as u32)%64u32) as u64 == shift_right & 63u64) by(bit_vector);
}
"""
SIGNED_GHOST="""
proof {
    let n=shift_right & 63u64;
    assert((shift_right & 63u64) <= 63u64) by(bit_vector);
    assert(n <= 63u64);
    assert(n<=63u64 ==> ((shift_left as i64) >> (n as u32)) as u64
        == if n==0u64 || shift_left<0x8000_0000_0000_0000u64 {
            shift_left >> n
        } else {
            (shift_left >> n) | (0xffff_ffff_ffff_ffffu64 << ((64u64-n) as u64))
        }) by(bit_vector);
}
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
        entry.len()==4, x@.len()==4, hi@==entry_hi,
        rt.memory@==entry_memory, rt.globals@==entry_globals,
        pc==0 || pc==3,
        if pc==0 { x@==entry && rt.limits.fuel==entry_fuel }
        else { entry_fuel>=3 && rt.limits.fuel==entry_fuel-3
            && partial_slots(entry,x@) },
    decreases if pc==0 {1nat} else {0nat},
{"""
AFTER_COPY="""
proof {
    assert(x@[0]==binary_value(entry[0],entry[1]));
    assert(final_slots(entry,x@));
}
"""

def native_prefix(runtime):
    prefix=RUNTIME_PREFIX.replace("mod wasm_semantics;","extern crate wasm_semantics;")
    whole,tail=tick_tail(runtime)
    return prefix+"{\n"+tail+"\n}\n",whole,tail

def leaf_annotated(op,body):
    prefix=SHIFT_GHOST if op in ("rotl","rotr") else ""
    a="{"+prefix+body[1:]
    if "{"+a[1+len(prefix):]!=body:raise ValueError("leaf erasure differs")
    return a

def loop_annotated(op,body):
    shift=SHIFT_GHOST+(SIGNED_GHOST if op=="shr_s" else "")
    a=replace_once("{"+GHOST+body[1:],"loop{",LOOP)
    # Insert only erased, source-level bitvector/shift facts before the real
    # assignment; preserve the actual generated executable Rust byte-for-byte.
    a=replace_once(a,"x[2]=",shift+"x[2]=")
    a=replace_once(a,"return Ok(Step::Return);",AFTER_COPY+"return Ok(Step::Return);")
    erased=replace_once(a,LOOP,"loop{")
    erased=replace_once(erased,shift,"")
    erased=replace_once(erased,AFTER_COPY,"")
    if "{"+erased[1+len(GHOST):]!=body:raise ValueError("loop erasure differs")
    return a

def make(op,prefix,leaf,dispatch,wide):
    instr,expr,shape=OPS[op]
    s=prefix+"\n"+wide+"\n"+SPEC.replace("@EXPRESSION@",expr)
    dsig,dbody=dispatch
    dsig=dsig.replace("->Result<Step,Trap>","->(result: Result<Step,Trap>)",1)
    if shape=="leaf":
        lsig,lbody=leaf
        s+=lsig+LEAF_CONTRACT+leaf_annotated(op,lbody)+dsig+LEAF_DISPATCH+dbody
        at_end="final_slots"
    else:
        s+=dsig+LOOP_DISPATCH+loop_annotated(op,dbody)
        at_end="partial_slots"
    return s+BRIDGE.replace("@INSTR@",instr).replace("@AT_END@",at_end)+"\n}\n"

def verify(verus,cmd,cwd,log,negative,timeout):
    p=subprocess.run([str(verus),*cmd],cwd=cwd,timeout=timeout,text=True,
        stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    log.write_text(p.stdout);print(p.stdout,end="")
    m=re.search(r"verification results:: (\d+) verified, (\d+) errors",p.stdout)
    if not m:raise RuntimeError("missing proof result")
    v,e=map(int,m.groups())
    diagnostics=[x for x in re.findall(r"^error: (.+)$",p.stdout,re.M) if not x.startswith("aborting due to")]
    if negative is None:
        if p.returncode!=0 or v==0 or e!=0 or diagnostics:raise RuntimeError("positive i64 proof failed")
    else:
        category, marker, maximum = negative
        if (p.returncode!=1 or e!=1 or not diagnostics or len(diagnostics)>maximum
            or set(diagnostics)!={category} or cmd[-1] not in p.stdout or marker not in p.stdout):
            raise RuntimeError("unexpected i64 negative proof diagnostic")
    return {"exit":p.returncode,"verified":v,"errors":e,"diagnostics":diagnostics,
        "expected_diagnostic":negative,"log_sha256":digest(p.stdout.encode())}

def run(args):
    out=args.output.resolve();out.mkdir(parents=True,exist_ok=False)
    producer=out/"source-model";producer.mkdir()
    semantics=args.semantics.read_bytes()
    (producer/"wasm_semantics.rs").write_bytes(semantics)
    flags=["--crate-type","lib","--num-threads","1","--no-cheating"]
    exported=verify(args.verus,[*flags,"--crate-name","wasm_semantics",
        "--export","wasm_semantics.vir","--compile","-o","libwasm_semantics.rlib","wasm_semantics.rs"],
        producer,producer/"export.log",None,args.timeout)
    artifacts={n:digest((producer/n).read_bytes()) for n in ("wasm_semantics.vir","libwasm_semantics.rlib")}
    evidence={"scope":"actual emitted i64 nontrapping leaf and shift dispatchers; exact deterministic native tick tail; native polling/link/execute unproved",
        "independent_semantics_sha256":digest(semantics),"source_semantics_export":exported,
        "source_semantics_artifacts":artifacts,"compiler_sha256":digest(args.igata_bin.read_bytes()),
        "verifier_version":subprocess.check_output([str(args.verus),"--version"],text=True).strip(),
        "operators":{}}
    for op in args.op:
        case=out/op;case.mkdir()
        wat=f'(module (func (export "{op}") (param i64 i64) (result i64) local.get 0 local.get 1 i64.{op}))\n'.encode()
        (case/"input.wat").write_bytes(wat)
        guest=case/"guest"
        subprocess.run([str(args.igata_bin),"compile",str(case/"input.wat"),"-o",str(guest)],check=True,timeout=args.timeout)
        paths={n:guest/n for n in ("src/part0.rs","src/runtime.rs","src/lib.rs","Cargo.toml")}
        data={n:p.read_bytes() for n,p in paths.items()}
        part=data["src/part0.rs"].decode();runtime=data["src/runtime.rs"].decode()
        wide=re.findall(r"pub const WIDE:bool=false;",data["src/lib.rs"].decode())
        if len(wide)!=1:raise ValueError("unsupported wide mode")
        prefix,whole,tail=native_prefix(runtime)
        dispatch=function_parts(part,DISPATCH_SIG)
        shape=OPS[op][2];leaf=function_parts(part,LEAF_SIG) if shape=="leaf" else None
        candidates={"positive":(leaf,dispatch)}
        if leaf:
            candidates["wrong_value"]=((leaf[0],wrong_value(leaf[1])),dispatch)
        else:
            candidates["wrong_value"]=(None,(dispatch[0],wrong_value(dispatch[1])))
        candidates["wrong_fuel"]=(leaf,(dispatch[0],replace_once(dispatch[1],"rt.tick(3)?;","rt.tick(2)?;")))
        proof=case/"proof";proof.mkdir()
        results={}
        for name,(l,d) in candidates.items():
            if any(digest((producer/n).read_bytes())!=h for n,h in artifacts.items()):
                raise RuntimeError("verified independent source export changed")
            file=proof/f"{name}.rs";file.write_text(make(op,prefix,l,d,wide[0]))
            if name=="positive":
                expected=None
            elif shape=="leaf" and name=="wrong_value":
                expected=("postcondition not satisfied","ensures final_slots(old(x)@,final(x)@)",1)
            elif shape=="leaf":
                expected=("postcondition not satisfied","final(rt).limits.fuel==old(rt).limits.fuel-4",2)
            elif name=="wrong_value":
                expected=("invariant not satisfied at end of loop body","partial_slots(entry,x@)",1)
            else:
                expected=("invariant not satisfied at end of loop body","entry_fuel-3",1)
            results[name]=verify(args.verus,[*flags,"--import",f"wasm_semantics={producer/'wasm_semantics.vir'}",
                "--extern",f"wasm_semantics={producer/'libwasm_semantics.rlib'}",file.name],
                proof,file.with_suffix(".log"),expected,args.timeout)
            if name!="positive" and results[name]["verified"]!=results["positive"]["verified"]-1:
                raise RuntimeError("negative not exact one failed proof function")
        if any(paths[n].read_bytes()!=b for n,b in data.items()):raise RuntimeError("ordinary artifact changed")
        evidence["operators"][op]={"shape":shape,"input_wat_sha256":digest(wat),
            "part_sha256":digest(data["src/part0.rs"]),"runtime_sha256":digest(data["src/runtime.rs"]),
            "lib_sha256":digest(data["src/lib.rs"]),"manifest_sha256":digest(data["Cargo.toml"]),
            "actual_dispatch_sha256":digest(dispatch[1].encode()),
            "actual_leaf_sha256":digest(leaf[1].encode()) if leaf else None,
            "native_tick_sha256":digest(whole.encode()),"native_tick_tail_sha256":digest(tail.encode()),
            "results":results}
        (out/"evidence.json").write_text(json.dumps(evidence,indent=2)+"\n")
    print(json.dumps(evidence,indent=2))

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--igata-bin",type=pathlib.Path,required=True)
    p.add_argument("--verus",type=pathlib.Path,required=True)
    p.add_argument("--semantics",type=pathlib.Path,default=HERE/"wasm_semantics.rs")
    p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--op",nargs="+",choices=OPS,default=list(OPS))
    p.add_argument("--timeout",type=int,default=120)
    a=p.parse_args()
    a.igata_bin=a.igata_bin.resolve(strict=True);a.verus=a.verus.resolve(strict=True);a.semantics=a.semantics.resolve(strict=True)
    run(a)
if __name__=="__main__":main()
