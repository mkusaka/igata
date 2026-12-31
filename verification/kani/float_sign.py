#!/usr/bin/env python3
"""Prepare exact fixed-op float sign native projections and actual dispatches."""
from __future__ import annotations
import argparse,json,pathlib,re,subprocess,sys,tempfile
sys.dont_write_bytecode=True
HERE=pathlib.Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent))
from verify_chain import DISPATCH_SIG,digest,function_parts,replace_once
from verify_control import tick_tail
from run import require_result
from signed_rem import write_json,raw_output

OPS={
 "f32_abs":(32,1,0,0x8b,"f.abs().to_bits() as u64"),
 "f32_neg":(32,1,1,0x8c,"(-f).to_bits() as u64"),
 "f32_copysign":(32,2,2,0x98,"f.copysign(g).to_bits() as u64"),
 "f64_abs":(64,1,0,0x99,"d.abs().to_bits()"),
 "f64_neg":(64,1,1,0x9a,"(-d).to_bits()"),
 "f64_copysign":(64,2,2,0xa6,"d.copysign(e).to_bits()"),
}
VALUES={
 32:[0,1,0x7fffff,0x800000,0x3f800000,0x7f800000,0xff800000,0x80000000,
     0x7f800001,0xff800001,0x7fc00001,0xffc12345,0x7fffffff,0xffffffff,
     0x100000000,0x17f800001,0x8000000080000000,2**64-1],
 64:[0,1,0x000fffffffffffff,0x0010000000000000,0x3ff0000000000000,0x7ff0000000000000,
     0xfff0000000000000,0x8000000000000000,0x7ff0000000000001,0xfff0000000000001,
     0x7ff8000000000001,0xfff8123456789abc,0x7fffffffffffffff,2**64-1,
     0x0123456789abcdef,0xfedcba9876543210,0x8000000000000001,0x0010000000000001],
}
NAMES=("positive","wrong_sign","wrong_payload","wrong_fuel")
LABELS=("igata_float_sign_outcome","igata_float_sign_unrelated")
UNARY_SIG="pub fn unary(op: u8, a: u64) -> Result<u64, Trap>"
BINARY_SIG="pub fn binary(op: u8, a: u64, b: u64) -> Result<u64, Trap>"

def fixture():
    rows=[]
    for name,(bits,arity,_,_,_) in OPS.items():
        op=name.split("_",1)[1]
        params=" ".join([f"f{bits}"]*arity)
        args=" ".join(f"local.get {i}" for i in range(arity))
        rows.append(f'(func (export "{name}") (param {params}) (result f{bits}) {args} f{bits}.{op})')
    return ("(module\n"+"\n".join(rows)+"\n)\n").encode()

def project(runtime,name):
    bits,arity,kind,code,expr=OPS[name]
    sig=UNARY_SIG if arity==1 else BINARY_SIG
    _,body=function_parts(runtime,sig)
    original=[line for line in body.splitlines() if not line.strip().startswith("//") and line.strip()]
    setup=(["{","let x = a as u32;","let f = f32::from_bits(x);","let d = f64::from_bits(a);","Ok(match op {"]
           if arity==1 else ["{","let (x, y) = (a as u32, b as u32);","let (i, j) = (x as i32, y as i32);",
                "let (s, t) = (a as i64, b as i64);","let (f, g) = (f32::from_bits(x), f32::from_bits(y));",
                "let (d, e) = (f64::from_bits(a), f64::from_bits(b));","Ok(match op {"])
    lines=[line.strip() for line in original]
    if lines[:len(setup)]!=setup or lines[-3:]!=["_ => return Err(Trap::Unreachable),","})","}"]:
        raise RuntimeError("unfamiliar actual native setup/fallback")
    matching=[]
    for line in original[len(setup):-3]:
        pattern,sep,expr_text=line.strip().partition(" => ")
        if not sep or not expr_text.endswith(","):raise RuntimeError("unfamiliar actual native arm")
        selected=False
        for term in pattern.split(" if ",1)[0].split(" | "):
            if re.fullmatch(r"0x[0-9a-f]+",term):selected|=int(term,16)==code
            elif re.fullmatch(r"0x[0-9a-f]+\.\.=0x[0-9a-f]+",term):
                lo,hi=map(lambda s:int(s,16),term.split("..="));selected|=lo<=code<=hi
            else:raise RuntimeError("unfamiliar native opcode selector")
        if selected:matching.append(line)
    if [x.strip() for x in matching]!=[f"0x{code:x} => {expr},"]:
        raise RuntimeError("changed or overlapping fixed native sign arm")
    # Every setup line, selected arm and fallback/suffix is exact
    # from the real native function. Omitted match selectors have
    # been checked disjoint for the actual constant dispatch opcode.
    projected="\n".join([*original[:len(setup)],matching[0],*original[-3:]])
    return sig,body,projected

def binding(lib,part,name,index):
    bits,arity,_,code,_=OPS[name]
    export=f'"{name}"=>Some({index}),';func=f"Func::scalar({arity},1,{2*arity},Some(f{index})),"
    if lib.count(export)!=1 or lib.count(func)!=1:raise RuntimeError("actual float sign FUNC/lookup binding differs")
    m=re.search(r"static FUNCS:&\[Func\]=&\[\n(.*?)\n\];",lib,re.S)
    if not m or m.group(1).splitlines()[index]!=func:raise RuntimeError("actual float sign FUNC index differs")
    params=",".join(f"a{i}:f{bits}" for i in range(arity));args="".join(f"a{i}.to_bits() as u64," for i in range(arity))
    w=function_parts(lib,f"pub fn export_{name}(&mut self,{params})->Result<f{bits},Trap>")
    if w[1]!=f"{{let v=self.execute({index},&[{args}])?;Ok(f{bits}::from_bits(v[0] as _))}}":
        raise RuntimeError("actual float typed wrapper differs")
    d="".join(function_parts(part,DISPATCH_SIG.replace("fn f0(",f"fn f{index}(",1)))
    call=f"unary({code},x[1])?" if arity==1 else f"binary({code},x[2],x[3])?"
    if d.count(call)!=1 or d.count(f"rt.tick({arity+1})?;")!=1 or d.count("rt.tick(1)?;")!=1:
        raise RuntimeError("actual constant float sign dispatch changed")
    return d,digest("".join(w).encode())

def finite(args,case,names,count):
    file=case/"ordinary_modules.rs";file.write_text("\n".join(f'#[path="{n}.rs"] mod case_{n};' for n in names)+"\n")
    rows={}
    for edition in ("2024","2015"):
        with tempfile.TemporaryDirectory(prefix="igata-float-sign-wiring-",dir=case) as t:
            binary=pathlib.Path(t)/"tests"
            build=subprocess.run([args.rustc,f"--edition={edition}","--test",str(file),"-C","debuginfo=0","-o",str(binary)],
               cwd=case,timeout=60,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
            (case/f"ordinary-build-{edition}.log").write_text(build.stdout)
            if build.returncode!=0:raise RuntimeError("ordinary float sign wiring build failed")
            for n in names:
                r=subprocess.run([str(binary),f"case_{n}::ordinary_wiring","--exact","--nocapture"],cwd=case,
                   timeout=30,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
                (case/f"{n}.{edition}.ordinary.log").write_text(r.stdout)
                if n=="positive":
                    if r.returncode!=0 or "test result: ok. 1 passed; 0 failed" not in r.stdout or f"float sign ordinary wiring: {count} cases pass" not in r.stdout:
                        raise RuntimeError("ordinary float sign positive not completed")
                elif r.returncode!=101 or "test result: FAILED. 0 passed; 1 failed" not in r.stdout or LABELS[0] not in r.stdout:
                    raise RuntimeError("ordinary mutant failed unrelatedly")
                rows.setdefault(n,{})[edition]={"exit":r.returncode,"raw_log_sha256":digest(r.stdout.encode()),"build_log_sha256":digest(build.stdout.encode())}
    return rows

def verus_probe(args,case,name,sig,native):
    bits,arity,kind,code,expr=OPS[name];sign=2**(bits-1);mask=2**bits-1
    expected=f"(a & {mask}u64) & !{sign}u64" if kind==0 else f"(a & {mask}u64) ^ {sign}u64" if kind==1 else f"((a & {mask}u64) & !{sign}u64) | (b & {sign}u64)"
    signature=sig.replace("-> Result<u64, Trap>","-> (result:Result<u64,Trap>)")
    source="use vstd::prelude::*;\nverus!{\npub enum Trap { Unreachable }\n"+signature+f"\n requires op=={code},\n ensures result==Ok({expected}),\n"+native+"\n}\n"
    file=case/"verus_probe.rs";file.write_text(source)
    try:
        r=subprocess.run([str(args.verus),"--crate-type","lib","--num-threads","1","--no-cheating",file.name],
            cwd=case,timeout=60,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
        raw=raw_output(r.stdout);exit=r.returncode
    except subprocess.TimeoutExpired as exc:
        raw=raw_output(exc.stdout);exit=None
    (case/"verus_probe.log").write_bytes(raw)
    text=raw.decode(errors="replace")
    matches=re.findall(r"verification results:: (\d+) verified, (\d+) errors",text)
    status=("timeout_not_verified" if exit is None else "verified_selected_native_arm"
        if exit==0 and len(matches)==1 and int(matches[0][0])>0 and matches[0][1]=="0" else "unsupported_or_unproved")
    return {"status":status,"exit":exit,"results":matches,"source_sha256":digest(file.read_bytes()),
        "raw_log_sha256":digest(raw),"diagnostics":[line for line in text.splitlines() if line.startswith("error:")][:10]}

def prepare(args):
    out=args.output.resolve();out.mkdir(parents=True,exist_ok=False);igata=args.igata_bin.resolve(strict=True)
    wat=fixture();(out/"float.wat").write_bytes(wat);guest=out/"guest"
    subprocess.run([str(igata),"compile",str(out/"float.wat"),"-o",str(guest)],check=True,timeout=120)
    files=("src/part0.rs","src/runtime.rs","src/lib.rs","Cargo.toml");data={n:(guest/n).read_bytes() for n in files}
    part,lib,runtime=[data[n].decode() for n in ("src/part0.rs","src/lib.rs","src/runtime.rs")]
    if list((guest/"src").glob("part*.rs"))!=[guest/"src/part0.rs"] or lib.count("pub const WIDE:bool=false;")!=1:raise RuntimeError("unexpected float sign layout")
    _,lookup=function_parts(lib,"fn export(name:&str)->Option<usize>")
    lines=lookup.splitlines()
    if lines[:1]!=["{match name{"] or lines[-1:]!=["_=>None}}"] or set(lines[1:-1])!={f'"{op}"=>Some({i}),' for i,op in enumerate(OPS)} or len(lines[1:-1])!=len(OPS):
        raise RuntimeError("unexpected actual float export inventory")
    if sorted(map(int,re.findall(r"pub fn f(\d+)\(",part)))!=list(range(len(OPS))):raise RuntimeError("unexpected actual dispatcher inventory")
    whole,tick=tick_tail(runtime);template=(HERE/"float_sign_harness.rs.in").read_text()
    e={"status":"prepared_not_verified","scope":"actual fixed-op native float sign match arm with exact setup and complete actual dispatcher, arbitrary raw u64 operands, deterministic fuel and bounded modeled state; no whole-native-runtime refinement",
       "source":{"wat_sha256":digest(wat),"compiler_sha256":digest(igata.read_bytes()),"compiler_source_revision":args.compiler_source_revision,
                 "ordinary_generated_hashes":{n:digest(b) for n,b in data.items()}},
       "actual_tick_sha256":digest(whole.encode()),"actual_tick_tail_sha256":digest(tick.encode()),"unwind_bound":32,
       "selected_operators":args.op,"operators":{},"ordinary_rustc_version":subprocess.check_output([args.rustc,"-Vv"],text=True).strip()}
    for index,(name,(bits,arity,kind,code,expr)) in enumerate(OPS.items()):
        if name not in args.op:continue
        sig,body,native=project(runtime,name);dispatch,wrapper=binding(lib,part,name,index)
        mask=2**bits-1;sign=2**(bits-1);inf=0x7f800000 if bits==32 else 0x7ff0000000000000
        arm=f"0x{code:x} => {expr},"
        candidates={"positive":(native,dispatch),
            "wrong_sign":(replace_once(native,arm,f"0x{code:x} => ({expr}) ^ {sign}u64,"),dispatch),
            "wrong_payload":(replace_once(native,arm,f"0x{code:x} => ({expr}) ^ 1u64,"),dispatch),
            "wrong_fuel":(native,replace_once(dispatch,f"rt.tick({arity+1})?;",f"rt.tick({arity})?;"))}
        vals="["+",".join(str(x)+"u64" for x in VALUES[bits])+"]";count=18*(18 if arity==2 else 1)*6;covers=6+(arity==2)
        case=out/name;case.mkdir();hashes={}
        for n,(proj,d) in candidates.items():
            txt=template
            for mark,value in {"@MASK@":str(mask),"@SIGN@":str(sign),"@INF@":str(inf),"@KIND@":str(kind),
                 "@COST@":str(arity+1),"@SLOTS@":str(2*arity),"// @TICK_TAIL@":tick,"// @NATIVE@":sig+proj,
                 "// @DISPATCH@":d,"@FNAME@":f"f{index}","@INPUT@":"[a,scratch[0]]" if arity==1 else "[a,b,scratch[0],scratch[1]]",
                 "@PARTIAL@":"[a,word]" if arity==1 else "[a,b,word,b]","@FINAL@":"[word,word]" if arity==1 else "[word,b,word,b]",
                 "@EXTRA_COVER@":"kani::cover!(fuel>COST && (a&SIGN)!=(b&SIGN));" if arity==2 else "",
                 "@VALUES_TYPE@":"[u64;18]","@VALUES@":vals,"@VALUES_B@":"values" if arity==2 else "[0u64]",
                 "@FINITE_CASES@":str(count)}.items():txt=replace_once(txt,mark,value)
            if any(txt.count(b)!=1 for b in (sig+proj,d,tick)):raise RuntimeError("exact native/dispatch body lost")
            f=case/(n+".rs");f.write_text(txt);hashes[f.name]=digest(f.read_bytes())
        row={"index":index,"bits":bits,"arity":arity,"fixed_opcode":code,"actual_native_body_sha256":digest(body.encode()),
             "selected_native_projection_sha256":digest(native.encode()),"actual_dispatch_sha256":digest(dispatch.encode()),
             "typed_wrapper_sha256":wrapper,"candidates":hashes,"covers":covers,"finite_cases_per_edition":count}
        e["operators"][name]=row;write_json(out/"generation.json",e)
        if args.verus is not None:row["verus_native_probe"]=verus_probe(args,case,name,sig,native)
        row["ordinary"]=finite(args,case,NAMES,count);write_json(out/"generation.json",e)
    if any((guest/n).read_bytes()!=b for n,b in data.items()):raise RuntimeError("normal guest altered")
    e["total_ordinary_positive_cases"]=2*sum(row["finite_cases_per_edition"] for row in e["operators"].values())
    write_json(out/"generation.json",e);return e

def run_kani(args,e):
    out=args.output.resolve();version=subprocess.check_output(["kani","--version"],text=True,timeout=30)
    if not re.search(r"\b0\.69\.0\b",version):raise RuntimeError("wrong pinned Kani version")
    progress={"status":"running","kani_version":version.strip(),"generation_sha256":digest((out/"generation.json").read_bytes()),
        "selected_operators":args.op,"selected_variants":args.variant,"runs":{name:{} for name in args.op}}
    failures=[];path=out/"kani_progress.json";write_json(path,progress)
    for name in args.op:
        row=e["operators"][name]
        for v in args.variant:
            case=out/name;file=case/f"{v}.rs";log=case/f"{v}.kani.log";rp=case/f"{v}.kani.receipt.json"
            hash=row["candidates"][file.name]
            receipt={"operator":name,"variant":v,"status":"running","candidate_sha256":hash,
              "required_labels":list(LABELS),"expected_covers":row["covers"],"timeout_seconds":180}
            progress["runs"][name][v]=receipt;write_json(rp,receipt);write_json(path,progress)
            if digest(file.read_bytes())!=hash:receipt.update(status="rejected",reason="candidate hash")
            else:
                try:
                    proc=subprocess.run(["kani",file.name,"--harness","prove_float_sign","--output-format","regular"],
                      cwd=case,timeout=180,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
                    raw=raw_output(proc.stdout);log.write_bytes(raw);receipt.update(exit=proc.returncode,raw_log_sha256=digest(raw),raw_log_bytes=len(raw))
                    try:report=require_result(proc.returncode,raw.decode(errors="replace"),LABELS,None if v=="positive" else LABELS[0],row["covers"])
                    except RuntimeError as exc:receipt.update(status="rejected",reason=str(exc))
                    else:receipt.update(status="accepted",result=report)
                except subprocess.TimeoutExpired as exc:
                    raw=raw_output(exc.stdout);log.write_bytes(raw);receipt.update(status="timeout",exit=None,raw_log_sha256=digest(raw),raw_log_bytes=len(raw))
                except OSError as exc:receipt.update(status="launch_failed",exit=None,reason=str(exc))
            if receipt["status"]!="accepted":failures.append((name,v,receipt["status"]))
            write_json(rp,receipt);write_json(path,progress);print(json.dumps(receipt,separators=(",",":")),flush=True)
    progress["status"]="failed" if failures else "bounded_model_check_passed" if set(args.variant)==set(NAMES) else "partial_accepted"
    progress["failures"]=failures;write_json(path,progress)
    if progress["status"]=="bounded_model_check_passed":e.update(status=progress["status"],kani_version=version.strip(),runs=progress["runs"]);write_json(out/"kani_evidence.json",e)
    print(json.dumps({"status":progress["status"],"selected":len(args.op)*len(args.variant),"failures":failures}),flush=True)
    if failures:raise RuntimeError("one or more float sign cases unaccepted")

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--igata-bin",type=pathlib.Path,required=True);p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--compiler-source-revision");p.add_argument("--rustc",default="rustc");p.add_argument("--verus",type=pathlib.Path)
    p.add_argument("--op",nargs="+",choices=OPS,default=list(OPS));p.add_argument("--variant",nargs="+",choices=NAMES,default=list(NAMES));p.add_argument("--run-kani",action="store_true")
    a=p.parse_args();a.verus=a.verus.resolve() if a.verus is not None else None
    if len(set(a.op))!=len(a.op) or len(set(a.variant))!=len(a.variant):raise ValueError("duplicate selection")
    e=prepare(a)
    if a.run_kani:run_kani(a,e)
if __name__=="__main__":main()
