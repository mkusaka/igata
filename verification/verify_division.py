#!/usr/bin/env python3
"""Prove actual div/rem dispatcher and its fixed-op native integer arms.

The full native helper contains floating-point and other unrelated arms.
Only the exact cast statements, zero guard, selected arm and fallback are
projected here. Other arms and native polling/link/execute are not proved.
"""
from __future__ import annotations
import argparse,json,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from verify_chain import HERE,DISPATCH_SIG,digest,function_parts,replace_once
from verify_i64 import native_prefix,verify

NATIVE_SIG="pub fn binary(op: u8, a: u64, b: u64) -> Result<u64, Trap>"
OPS={
 "i32_div_u":(32,"div_u","DivU",0x6e,"(x / y) as u64","(x % y) as u64"),
 "i32_rem_u":(32,"rem_u","RemU",0x70,"(x % y) as u64","(x / y) as u64"),
 "i64_div_u":(64,"div_u","DivU",0x80,"a / b","a % b"),
 "i64_rem_u":(64,"rem_u","RemU",0x82,"a % b","a / b"),
 "i32_div_s":(32,"div_s","DivS",0x6d,"i.checked_div(j).ok_or(Trap::IntegerOverflow)? as u32 as u64","(i.checked_div(j).ok_or(Trap::IntegerOverflow)? as u32 as u64) ^ 1u64"),
 "i64_div_s":(64,"div_s","DivS",0x7f,"s.checked_div(t).ok_or(Trap::IntegerOverflow)? as u64","(s.checked_div(t).ok_or(Trap::IntegerOverflow)? as u64) ^ 1u64"),
}
SIGNED_LEMMAS="""
proof fn lemma_signed_mod_negative(v:int) by(nonlinear_arith)
    requires -@SIGN@ <= v, v<0,
    ensures v%@MOD@ == v+@MOD@,
{}
proof fn lemma_signed_mod_positive(v:int) by(nonlinear_arith)
    requires 0 <= v, v<@SIGN@,
    ensures v%@MOD@ == v,
{}
proof fn lemma_signed_decode(x:u@BITS@)
    ensures ((x as i@BITS@) as int)==signed_i@BITS@(x),
{
    if x < @SIGN@u@BITS@ {
        assert(x < @SIGN@u@BITS@ ==> ((x as i@BITS@) as i@WIDE@)==x as i@WIDE@) by(bit_vector);
    } else {
        assert(x >= @SIGN@u@BITS@ ==> ((x as i@BITS@) as i@WIDE@)==(((x as i@WIDE@)-@MOD@i@WIDE@) as i@WIDE@)) by(bit_vector);
    }
}
proof fn lemma_signed_encode(x:i@BITS@)
    ensures (x as u@BITS@) as int == (x as int)%@MOD@,
{
    if x<0 {
        assert(x<0 ==> (x as u@BITS@) as i@WIDE@ == (((x as i@WIDE@)+@MOD@i@WIDE@) as i@WIDE@)) by(bit_vector);
        lemma_signed_mod_negative(x as int);
    } else {
        assert(x>=0 ==> (x as u@BITS@) as i@WIDE@ == x as i@WIDE@) by(bit_vector);
        lemma_signed_mod_positive(x as int);
    }
}
proof fn lemma_q_bound(p:int,d:int) by(nonlinear_arith)
    requires p>=0,d>0,
    ensures 0 <= p/d <= p, d>1 && p>0 ==> p/d < p,
{}
proof fn lemma_neg_div(p:int,d:int) by(nonlinear_arith)
    requires p>=0,d>0,
    ensures p/(-d)==-(p/d),
{}
"""
SIGNED_GHOST="""
    proof {
        lemma_signed_decode(@RAW_LEFT@);
        lemma_signed_decode(@RAW_RIGHT@);
        let signed_left=@SLEFT@ as int;
        let signed_right=@SRIGHT@ as int;
        assert(signed_left==signed_i@BITS@(@RAW_LEFT@));
        assert(signed_right==signed_i@BITS@(@RAW_RIGHT@));
        if signed_right != 0 {
            let p = if signed_left<0 { -signed_left } else { signed_left };
            let d = if signed_right<0 { -signed_right } else { signed_right };
            if signed_right<0 {
                lemma_neg_div(p,d);
            }
            let q=vstd::arithmetic::div_mod::rust_div(signed_left,signed_right);
            assert(trunc_quotient(signed_left,signed_right)==Some(q));
            if !(signed_left == -@SIGN@ && signed_right == -1) {
                lemma_q_bound(p,d);
                assert(-@SIGN@ <= q < @SIGN@);
                assert((q as i@BITS@) as int == q);
                lemma_signed_encode(q as i@BITS@);
                assert(((q as i@BITS@) as u@BITS@)==((q%@MOD@) as u@BITS@));
            }
        }
    }
"""
def signed_specialize(s,bits):
    raw_left,raw_right,sleft,sright=("x","y","i","j") if bits==32 else ("a","b","s","t")
    for k,v in {"@BITS@":str(bits),"@WIDE@":str(2*bits),"@SIGN@":str(2**(bits-1)),"@MOD@":str(2**bits),
        "@RAW_LEFT@":raw_left,"@RAW_RIGHT@":raw_right,"@SLEFT@":sleft,"@SRIGHT@":sright}.items():
        s=s.replace(k,v)
    return s

def annotate_native(bits,instr,projection):
    if instr!="DivS":return "",projection
    ghost=signed_specialize(SIGNED_GHOST,bits)
    body=replace_once(projection,"    Ok(match op {",ghost+"    Ok(match op {")
    if replace_once(body,ghost,"")!=projection:raise ValueError("signed ghost erasure changed actual native projection")
    return signed_specialize(SIGNED_LEMMAS,bits),body

NATIVE_SPEC="""
pub open spec fn expected_native(a:u64,b:u64)->Result<u64,Trap> {
    match i@BITS@_numeric_result(Instr::I@BITS@@INSTR@,@LEFT@,@RIGHT@) {
        I@BITS@NumericResult::Value(v)=>Ok(v as u64),
        I@BITS@NumericResult::Trap(TrapKind::IntegerDivisionByZero)=>Err(Trap::IntegerDivisionByZero),
        I@BITS@NumericResult::Trap(TrapKind::IntegerOverflow)=>Err(Trap::IntegerOverflow),
        _=>Err(Trap::Unreachable)
    }
}
pub open spec fn expected_source(a:u64,b:u64,store:Store)->Transition {
    match expected_native(a,b) {
        Ok(v)=>Transition::Return(seq![Value::I@BITS@(v as u@BITS@)],store),
        Err(Trap::IntegerDivisionByZero)=>Transition::Trap(TrapKind::IntegerDivisionByZero,store),
        Err(Trap::IntegerOverflow)=>Transition::Trap(TrapKind::IntegerOverflow,store),
        _=>Transition::Invalid,
    }
}
"""
NATIVE_CONTRACT="""
pub fn binary(op:u8,a:u64,b:u64)->(result:Result<u64,Trap>)
    requires op==@CODE@u8,
    ensures result==expected_native(a,b),
"""
SPEC="""
pub open spec fn copied_operands(before:Seq<u64>,after:Seq<u64>)->bool {
    after.len()==4 && after[0]==before[0] && after[1]==before[1]
        && after[2]==before[0] && after[3]==before[1]
}
pub open spec fn partial_value(before:Seq<u64>,after:Seq<u64>,value:u64)->bool {
    after.len()==4 && after[0]==before[0] && after[1]==before[1]
        && after[2]==value && after[3]==before[1]
}
pub open spec fn final_value(before:Seq<u64>,after:Seq<u64>,value:u64)->bool {
    after.len()==4 && after[0]==value && after[1]==before[1]
        && after[2]==value && after[3]==before[1]
}
pub open spec fn division_outcome(before:Seq<u64>,after:Seq<u64>,fuel:u64,
    remaining:u64,result:Result<Step,Trap>)->bool {
    if fuel<3 {
        result==Err(Trap::FuelExhausted) && remaining==fuel && after==before
    } else {
        match expected_native(before[0],before[1]) {
            Err(trap)=>result==Err(trap) && remaining==fuel-3
                && copied_operands(before,after),
            Ok(value)=>if fuel==3 {
                result==Err(Trap::FuelExhausted) && remaining==0
                    && partial_value(before,after,value)
            } else {
                result==Ok(Step::Return) && remaining==fuel-4
                    && final_value(before,after,value)
            }
        }
    }
}
"""
CONTRACT="""
    requires old(x)@.len()==4, pc==0,
    ensures
        final(hi)@==old(hi)@, final(rt).memory@==old(rt).memory@,
        final(rt).globals@==old(rt).globals@,
        division_outcome(old(x)@,final(x)@,old(rt).limits.fuel,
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
        entry.len()==4, x@.len()==4, hi@==entry_hi,
        rt.memory@==entry_memory, rt.globals@==entry_globals,
        pc==0 || pc==3,
        if pc==0 { x@==entry && rt.limits.fuel==entry_fuel }
        else { entry_fuel>=3 && rt.limits.fuel==entry_fuel-3
            && expected_native(entry[0],entry[1])==Ok(x@[2])
            && partial_value(entry,x@,x@[2]) },
    decreases if pc==0 {1nat} else {0nat},
{"""
AFTER_COPY="""
proof {
    assert(expected_native(entry[0],entry[1])==Ok(x@[2]));
    assert(final_value(entry,x@,x@[2]));
}
"""
BRIDGE="""
pub fn verify_division(rt:&mut Runtime,x:&mut[u64],hi:&mut[u64],base:usize)
    -> (result:Result<Step,Trap>)
    requires old(x)@.len()==4,
    ensures
        model_store(final(rt))==model_store(old(rt)), final(hi)@==old(hi)@,
        division_outcome(old(x)@,final(x)@,old(rt).limits.fuel,
            final(rt).limits.fuel,result),
        i@BITS@_numeric_transition(Instr::I@BITS@@INSTR@,@ENTRY_LEFT@,@ENTRY_RIGHT@,
            model_store(old(rt))) == expected_source(old(x)@[0],old(x)@[1],model_store(final(rt))),
{
    let ghost left=x@[0];
    let ghost right=x@[1];
    let ghost store=model_store(rt);
    proof {
        lemma_wasm_i@BITS@_numeric(Instr::I@BITS@@INSTR@,@LEFT@,@RIGHT@);
        lemma_i@BITS@_numeric_transition(Instr::I@BITS@@INSTR@,@LEFT@,@RIGHT@,store);
    }
    let result=f0(rt,x,hi,0usize,base);
    proof { assert(model_store(rt)==store); }
    result
}
"""
def specialize(s,bits,instr,code,left="a",right="b"):
    cast=" as u32" if bits==32 else ""
    for k,v in {"@BITS@":str(bits),"@INSTR@":instr,"@CODE@":str(code),
        "@LEFT@":left+cast,"@RIGHT@":right+cast,
        "@ENTRY_LEFT@":"old(x)@[0]"+cast,"@ENTRY_RIGHT@":"old(x)@[1]"+cast}.items():
        s=s.replace(k,v)
    return s

def project_native(runtime,op,operators=OPS):
    bits,_,instr,code,expr,even_wrong=operators[op]
    _,body=function_parts(runtime,NATIVE_SIG)
    # Match only audited total operand casts and actual selected match arms.
    # The prefix, guard, arm, fallback and suffix are copied from the same
    # emitted native function, not recreated C/Rust arithmetic.
    ordered=(["let (x, y) = (a as u32, b as u32);"] if bits==32 else [])
    if instr in ("DivS","RemS"):
        ordered.append("let (i, j) = (x as i32, y as i32);" if bits==32 else "let (s, t) = (a as i64, b as i64);")
    ordered += [
        "Ok(match op {",
        "0x6d..=0x70 if y == 0 => return Err(Trap::IntegerDivisionByZero)," if bits==32
        else "0x7f..=0x82 if b == 0 => return Err(Trap::IntegerDivisionByZero),",
        f"0x{code:x} => {expr},",
        "_ => return Err(Trap::Unreachable),","})"]
    # Validate all omitted code: only these audited total primitive casts
    # precede the match; every omitted integer/float arm has a selector
    # disjoint from this fixed opcode. Refuse a changed/overlapping arm
    # rather than proving a favorable projection of a changed program.
    original=[line.strip() for line in body.splitlines()]
    total_setup=[
        "{","let (x, y) = (a as u32, b as u32);",
        "let (i, j) = (x as i32, y as i32);",
        "let (s, t) = (a as i64, b as i64);",
        "let (f, g) = (f32::from_bits(x), f32::from_bits(y));",
        "let (d, e) = (f64::from_bits(a), f64::from_bits(b));",
        "Ok(match op {",
    ]
    if original[:len(total_setup)]!=total_setup or original[-2:]!=["})","}"]:
        raise ValueError("unfamiliar native binary setup")
    arms=original[len(total_setup):-2]
    if arms[-1:]!=["_ => return Err(Trap::Unreachable),"]:
        raise ValueError("unfamiliar native binary fallback")
    matching=[]
    for arm in arms[:-1]:
        pattern,sep,expr_text=arm.partition(" => ")
        if not sep or not expr_text.endswith(","):raise ValueError("unfamiliar native match arm")
        selector=pattern.split(" if ",1)[0]
        selected=False
        for term in selector.split(" | "):
            if re.fullmatch(r"0x[0-9a-f]+",term):
                selected|=int(term,16)==code
            elif re.fullmatch(r"0x[0-9a-f]+\.\.=0x[0-9a-f]+",term):
                lo,hi=map(lambda x:int(x,16),term.split("..="))
                selected|=lo<=code<=hi
            else:raise ValueError("unfamiliar native match selector")
        if selected:matching.append(arm)
    if matching!=ordered[-4:-2]:raise ValueError("native selected-arm order/overlap changed")
    lines=[line for line in body.splitlines() if line.strip() in ordered]
    if [line.strip() for line in lines]!=ordered:raise ValueError("native binary no longer matches audited fixed-op projection")
    projection="{\n"+"\n".join(lines)+"\n}"
    return body,projection

def annotate(body):
    a=replace_once("{"+GHOST+body[1:],"loop{",LOOP)
    a=replace_once(a,"return Ok(Step::Return);",AFTER_COPY+"return Ok(Step::Return);")
    erased=replace_once(replace_once(a,LOOP,"loop{"),AFTER_COPY,"")
    if "{"+erased[1+len(GHOST):]!=body:raise ValueError("erased annotations changed actual dispatch body")
    return a

def overlay(op,prefix,projection,dispatch,wide):
    bits,_,instr,code,_,_=OPS[op]
    sig,body=dispatch
    sig=sig.replace("->Result<Step,Trap>","->(result: Result<Step,Trap>)",1)
    lemmas,actual=annotate_native(bits,instr,projection)
    return (prefix+specialize(NATIVE_SPEC,bits,instr,code)+lemmas+specialize(NATIVE_CONTRACT,bits,instr,code)
        +actual+"\n"+wide+SPEC+sig+CONTRACT+annotate(body)
        +specialize(BRIDGE,bits,instr,code,"left","right")+"\n}\n")

def run(args):
    out=args.output.resolve();out.mkdir(parents=True,exist_ok=False)
    producer=out/"source-model";producer.mkdir()
    semantics=args.semantics.read_bytes();(producer/"wasm_semantics.rs").write_bytes(semantics)
    flags=["--crate-type","lib","--num-threads","1","--no-cheating"]
    exported=verify(args.verus,[*flags,"--crate-name","wasm_semantics",
        "--export","wasm_semantics.vir","--compile","-o","libwasm_semantics.rlib","wasm_semantics.rs"],
        producer,producer/"export.log",None,args.timeout)
    source_artifacts={n:digest((producer/n).read_bytes()) for n in ("wasm_semantics.vir","libwasm_semantics.rlib")}
    evidence={"scope":"actual emitted i32/i64 unsigned div/rem and signed division fixed-op native integer projection and exact dispatcher; deterministic native fuel tick tail; signed rem/other arms/polling/link/execute unproved",
        "independent_semantics_sha256":digest(semantics),"source_semantics_export":exported,
        "source_semantics_artifacts":source_artifacts,"compiler_sha256":digest(args.igata_bin.read_bytes()),
        "verifier_version":subprocess.check_output([str(args.verus),"--version"],text=True).strip(),
        "operators":{}}
    for op in args.op:
        bits,wasm_op,instr,code,expr,wrong_expr=OPS[op]
        case=out/op;case.mkdir()
        wat=f'(module (func (export "{op}") (param i{bits} i{bits}) (result i{bits}) local.get 0 local.get 1 i{bits}.{wasm_op}))\n'.encode()
        (case/"input.wat").write_bytes(wat);guest=case/"guest"
        subprocess.run([str(args.igata_bin),"compile",str(case/"input.wat"),"-o",str(guest)],check=True,timeout=args.timeout)
        paths={n:guest/n for n in ("src/part0.rs","src/runtime.rs","src/lib.rs","Cargo.toml")}
        data={n:p.read_bytes() for n,p in paths.items()}
        part=data["src/part0.rs"].decode();runtime=data["src/runtime.rs"].decode()
        wide=re.findall(r"pub const WIDE:bool=false;",data["src/lib.rs"].decode())
        if len(wide)!=1:raise ValueError("unsupported wide mode")
        prefix,tick_whole,tick_body=native_prefix(runtime)
        prefix=replace_once(prefix,"StackOverflow, Unreachable, FuelExhausted","StackOverflow, Unreachable, FuelExhausted, IntegerDivisionByZero, IntegerOverflow")
        native_body,projected=project_native(runtime,op)
        duplicate=replace_once(native_body,"Ok(match op {",f"Ok(match op {{\n        0x{code:x} => 0,")
        try:
            project_native(replace_once(runtime,native_body,duplicate),op)
        except ValueError:
            pass
        else:
            raise RuntimeError("overlapping native selector was accepted")
        dispatch=function_parts(part,DISPATCH_SIG)
        if dispatch[1].count(f"x[2]=binary({code},x[2],x[3])?;")!=1:
            raise ValueError("actual dispatcher opcode or shape changed")
        candidates={
            "positive":(projected,dispatch,None),
            "wrong_value":(replace_once(projected,f"=> {expr},",f"=> {wrong_expr},"),dispatch,
                ("postcondition not satisfied","ensures result==expected_native(a,b)",2)),
            "wrong_trap":(replace_once(projected,"=> return Err(Trap::IntegerDivisionByZero),","=> return Err(Trap::IntegerOverflow),"),dispatch,
                ("postcondition not satisfied","ensures result==expected_native(a,b)",2)),
            "wrong_fuel":(projected,(dispatch[0],replace_once(dispatch[1],"rt.tick(1)?;","rt.tick(0)?;")),
                ("postcondition not satisfied","division_outcome(old(x)@,final(x)@,old(rt).limits.fuel",2)),
        }
        if instr=="DivS":
            candidates["wrong_overflow"]=(replace_once(projected,".ok_or(Trap::IntegerOverflow)?",".ok_or(Trap::IntegerDivisionByZero)?"),dispatch,
                ("postcondition not satisfied","ensures result==expected_native(a,b)",2))
        proof=case/"proof";proof.mkdir()
        results={}
        for name,(n,d,expected) in candidates.items():
            if any(digest((producer/k).read_bytes())!=h for k,h in source_artifacts.items()):raise RuntimeError("verified independent source export changed")
            file=proof/f"{name}.rs";file.write_text(overlay(op,prefix,n,d,wide[0]))
            results[name]=verify(args.verus,[*flags,"--import",f"wasm_semantics={producer/'wasm_semantics.vir'}",
                "--extern",f"wasm_semantics={producer/'libwasm_semantics.rlib'}",file.name],
                proof,file.with_suffix(".log"),expected,args.timeout)
            if name!="positive" and results[name]["verified"]!=results["positive"]["verified"]-1:
                raise RuntimeError("negative not exact one failed proof function")
        if any(paths[n].read_bytes()!=b for n,b in data.items()):raise RuntimeError("ordinary artifact changed")
        evidence["operators"][op]={"input_wat_sha256":digest(wat),
            "part_sha256":digest(data["src/part0.rs"]),"runtime_sha256":digest(data["src/runtime.rs"]),
            "lib_sha256":digest(data["src/lib.rs"]),"manifest_sha256":digest(data["Cargo.toml"]),
            "actual_dispatch_sha256":digest(dispatch[1].encode()),
            "actual_native_binary_body_sha256":digest(native_body.encode()),
            "selected_native_projection_sha256":digest(projected.encode()),
            "overlapping_selector_negative":"rejected_before_verification",
            "native_tick_sha256":digest(tick_whole.encode()),"native_tick_tail_sha256":digest(tick_body.encode()),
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
