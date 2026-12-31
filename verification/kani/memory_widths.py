#!/usr/bin/env python3
"""Prepare exact emitted generic memory-width Kani cases and strict controls."""
from __future__ import annotations
import argparse,json,pathlib,re,subprocess,sys,tempfile
sys.dont_write_bytecode=True
HERE=pathlib.Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent))
from verify_chain import DISPATCH_SIG,digest,function_parts,replace_once
from verify_control import tick_tail
from verify_memory_helpers import ADDRESS_SIG,WINDOW_SIG,LOAD_SIG,STORE_SIG
from run import require_result
from signed_rem import write_json,raw_output

# width bytes, result bits, sign extension, actual store/load opcodes.
OPS={
 "i32_8s":(1,32,True,58,44), "i32_8u":(1,32,False,58,45),
 "i32_16s":(2,32,True,59,46), "i32_16u":(2,32,False,59,47),
 "i64_8s":(1,64,True,60,48), "i64_8u":(1,64,False,60,49),
 "i64_16s":(2,64,True,61,50), "i64_16u":(2,64,False,61,51),
 "i64_32s":(4,64,True,62,52), "i64_32u":(4,64,False,62,53),
 "i64_full":(8,64,False,55,41),
}
NAMES=("positive","wrong_store","wrong_load","wrong_window","wrong_fuel")
LABELS=("igata_width_memory_outcome","igata_width_memory_unrelated")

def fixture():
    functions=[]
    for name,(width,bits,sign,store,load) in OPS.items():
        s="store" if width*8==bits else f"store{width*8}"
        l="load" if width*8==bits else f"load{width*8}_{'s' if sign else 'u'}"
        functions.append(f'(func (export "{name}") (param i32 i{bits}) (result i{bits}) local.get 0 local.get 1 i{bits}.{s} local.get 0 i{bits}.{l})')
    return ("(module (memory 1)\n"+"\n".join(functions)+"\n)\n").encode()

def binding(lib,part,name,index,bits):
    export=f'"{name}"=>Some({index}),';func=f"Func::scalar(2,1,4,Some(f{index})),"
    if lib.count(export)!=1 or lib.count(func)!=1:raise RuntimeError("unexpected actual memory binding")
    m=re.search(r"static FUNCS:&\[Func\]=&\[\n(.*?)\n\];",lib,re.S)
    if not m or m.group(1).splitlines()[index]!=func:raise RuntimeError("actual memory FUNC order changed")
    wrap=function_parts(lib,f"pub fn export_{name}(&mut self,a0:i32,a1:i{bits})->Result<i{bits},Trap>")
    arg="a1 as u32 as u64" if bits==32 else "a1 as u64"
    if wrap[1]!=f"{{let v=self.execute({index},&[a0 as u32 as u64,{arg},])?;Ok(v[0] as i{bits})}}":
        raise RuntimeError("actual memory typed wrapper changed")
    d="".join(function_parts(part,DISPATCH_SIG.replace("fn f0(",f"fn f{index}(",1)))
    return d,digest("".join(wrap).encode())

def smoke(args,case,name):
    # Compile all five exact candidates as separate Rust modules in a
    # single test binary per edition. Each candidate is then executed
    # individually with its exact test name. Only own disposable test
    # executable is transient; source and raw logs remain in output.
    sources=case/"ordinary_modules.rs"
    sources.write_text("\n".join(f'#[path="{n}.rs"] mod case_{n};' for n in NAMES)+"\n")
    rows={}
    for edition in ("2024","2015"):
        with tempfile.TemporaryDirectory(prefix="igata-memory-width-smoke-",dir=case) as d:
            binary=pathlib.Path(d)/"tests"
            build=subprocess.run([args.rustc,f"--edition={edition}","--test",str(sources),"-C","debuginfo=0","-o",str(binary)],
                cwd=case,timeout=60,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
            blog=case/f"ordinary-build-{edition}.log";blog.write_text(build.stdout)
            if build.returncode!=0:raise RuntimeError(f"{name} edition{edition} ordinary build failed")
            for n in NAMES:
                result=subprocess.run([str(binary),f"case_{n}::ordinary_wiring","--exact","--nocapture"],cwd=case,
                    timeout=30,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
                log=case/f"{n}.{edition}.ordinary.log";log.write_text(result.stdout)
                if n=="positive":
                    if result.returncode!=0 or "test result: ok. 1 passed; 0 failed" not in result.stdout or "memory width ordinary wiring: 560 cases pass" not in result.stdout:
                        raise RuntimeError("ordinary positive not completed")
                elif result.returncode!=101 or "test result: FAILED. 0 passed; 1 failed" not in result.stdout or LABELS[0] not in result.stdout:
                    raise RuntimeError("ordinary negative did not fail intended property")
                rows.setdefault(n,{})[edition]={"exit":result.returncode,"raw_log_sha256":digest(result.stdout.encode()),
                    "build_log_sha256":digest(build.stdout.encode())}
    return rows

def prepare(args):
    out=args.output.resolve();out.mkdir(parents=True,exist_ok=False)
    compiler=args.igata_bin.resolve(strict=True);wat=fixture();(out/"memory.wat").write_bytes(wat)
    guest=out/"guest"
    subprocess.run([str(compiler),"compile",str(out/"memory.wat"),"-o",str(guest)],check=True,timeout=120)
    files=("src/part0.rs","src/runtime.rs","src/lib.rs","Cargo.toml")
    data={n:(guest/n).read_bytes() for n in files};part,lib,runtime=[data[n].decode() for n in ("src/part0.rs","src/lib.rs","src/runtime.rs")]
    if list((guest/"src").glob("part*.rs"))!=[guest/"src/part0.rs"] or lib.count("pub const WIDE:bool=false;")!=1:
        raise RuntimeError("unexpected memory artifact layout")
    _,lookup=function_parts(lib,"fn export(name:&str)->Option<usize>")
    lines=lookup.splitlines()
    if lines[:1]!=["{match name{"] or lines[-1:]!=["_=>None}}"] or set(lines[1:-1])!={f'"{op}"=>Some({i}),' for i,op in enumerate(OPS)} or len(lines[1:-1])!=len(OPS):
        raise RuntimeError("unexpected actual export inventory")
    if sorted(map(int,re.findall(r"pub fn f(\d+)\(",part)))!=list(range(len(OPS))):
        raise RuntimeError("unexpected actual dispatcher inventory")
    addr="".join(function_parts(runtime,ADDRESS_SIG));methods=["".join(function_parts(runtime,s)) for s in (WINDOW_SIG,LOAD_SIG,STORE_SIG)]
    tick_whole,tick=tick_tail(runtime)
    template=(HERE/"memory_widths_harness.rs.in").read_text()
    e={"status":"prepared_not_verified","scope":"exact generic native helper bodies and actual dispatch, 16-byte memory projection; arbitrary u32 address and raw u64 value/fuel, low/high scratch and two globals",
        "source":{"wat_sha256":digest(wat),"compiler_sha256":digest(compiler.read_bytes()),"compiler_source_revision":args.compiler_source_revision,
          "ordinary_generated_hashes":{n:digest(b) for n,b in data.items()}},
        "actual_address_sha256":digest(addr.encode()),"actual_native_method_sha256":[digest(x.encode()) for x in methods],
        "actual_tick_sha256":digest(tick_whole.encode()),"actual_tick_tail_sha256":digest(tick.encode()),
        "unwind_bound":64,"covers":6,"selected_operators":args.op,"operators":{},
        "ordinary_rustc_version":subprocess.check_output([args.rustc,"-Vv"],text=True).strip()}
    for index,(name,(width,bits,sign,store,load)) in enumerate(OPS.items()):
        if name not in args.op:continue
        d,wrapper=binding(lib,part,name,index,bits)
        mark_window=f"Runtime::checked_window(&mut rt.memory,x[2],0,{width})?"
        mark_store=f"Runtime::store_to(span2,{store},0,0,x[3])?;"
        mark_load=f"Runtime::load_from(span2,{load},0,0)?;"
        if any(d.count(m)!=1 for m in (mark_window,mark_store,mark_load)):
            raise RuntimeError("actual generic memory width/opcode mapping changed")
        # Wrong signedness for every narrow load, a wrong loaded bit for
        # the full-width load (which has no signedness distinction).
        wrong_load=(mark_load.replace(f"span2,{load},",f"span2,{load+(1 if sign else -1)},")
                    if width*8<bits else mark_load.replace("?;","?^1;"))
        candidates={"positive":d,"wrong_store":replace_once(d,mark_store,mark_store.replace("x[3]","x[3]^1")),
            "wrong_load":replace_once(d,mark_load,wrong_load),
            "wrong_window":replace_once(d,mark_window,mark_window.replace(f",0,{width})?",f",0,{width-1})?")),
            "wrong_fuel":replace_once(d,"rt.tick(5)?;","rt.tick(4)?;")}
        case=out/name;case.mkdir(); hashes={}
        for variant,dispatch in candidates.items():
            text=template
            for marker,value in {"@WIDTH@":str(width),"@LOAD_MASK@":str(2**(width*8)-1),
               "@SIGN_BIT@":str(2**(width*8-1)),"@TARGET_MASK@":str(2**bits-1),"@SIGNED@":str(sign).lower(),
               "// @ADDRESS@":addr,"// @TICK_TAIL@":tick,"// @NATIVE_METHODS@":"\n".join(methods),
               "// @DISPATCH@":dispatch,"@DISPATCH_CALL@":f"f{index}"}.items():
                text=replace_once(text,marker,value)
            if any(text.count(b)!=1 for b in (addr,tick,dispatch,*methods)):
                raise RuntimeError("actual native or emitted body not preserved exactly")
            file=case/f"{variant}.rs";file.write_text(text);hashes[file.name]=digest(file.read_bytes())
        row={"index":index,"width_bytes":width,"target_bits":bits,"signed":sign,"store_opcode":store,"load_opcode":load,
             "dispatcher_sha256":digest(d.encode()),"wrapper_sha256":wrapper,"candidates":hashes}
        e["operators"][name]=row;write_json(out/"generation.json",e)
        row["ordinary"]=smoke(args,case,name);write_json(out/"generation.json",e)
    if any((guest/n).read_bytes()!=b for n,b in data.items()):raise RuntimeError("normal guest mutated")
    e["ordinary_cases_per_operator_per_edition"]=560
    e["total_ordinary_positive_cases"]=560*2*len(e["operators"])
    write_json(out/"generation.json",e)
    return e

def verify(args,e):
    out=args.output.resolve();version=subprocess.check_output(["kani","--version"],text=True,timeout=30)
    if not re.search(r"\b0\.69\.0\b",version):raise RuntimeError("wrong pinned Kani version")
    progress={"status":"running","kani_version":version.strip(),"generation_sha256":digest((out/"generation.json").read_bytes()),
              "selected_operators":args.op,"selected_variants":args.variant,"runs":{n:{} for n in args.op}}
    failures=[];path=out/"kani_progress.json";write_json(path,progress)
    for name in args.op:
        row=e["operators"][name]
        for var in args.variant:
            case=out/name;file=case/f"{var}.rs";log=case/f"{var}.kani.log";receipt_path=case/f"{var}.kani.receipt.json"
            expected=row["candidates"][file.name]
            r={"operator":name,"variant":var,"candidate_sha256":expected,"status":"running",
               "expected_covers":6,"required_labels":list(LABELS),"timeout_seconds":180}
            progress["runs"][name][var]=r;write_json(receipt_path,r);write_json(path,progress)
            if digest(file.read_bytes())!=expected:r.update(status="rejected",reason="candidate hash")
            else:
                try:
                    proc=subprocess.run(["kani",file.name,"--harness","prove_memory_width","--output-format","regular"],
                        cwd=case,timeout=180,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
                    raw=raw_output(proc.stdout);log.write_bytes(raw);r.update(exit=proc.returncode,raw_log_sha256=digest(raw),raw_log_bytes=len(raw))
                    try:report=require_result(proc.returncode,raw.decode(errors="replace"),LABELS,None if var=="positive" else LABELS[0],6)
                    except RuntimeError as exc:r.update(status="rejected",reason=str(exc))
                    else:r.update(status="accepted",result=report)
                except subprocess.TimeoutExpired as exc:
                    raw=raw_output(exc.stdout);log.write_bytes(raw);r.update(status="timeout",exit=None,raw_log_sha256=digest(raw),raw_log_bytes=len(raw))
                except OSError as exc:r.update(status="launch_failed",exit=None,reason=str(exc))
            if r["status"]!="accepted":failures.append((name,var,r["status"]))
            write_json(receipt_path,r);write_json(path,progress);print(json.dumps(r,separators=(",",":")),flush=True)
    progress["status"]="failed" if failures else "bounded_model_check_passed" if set(args.variant)==set(NAMES) else "partial_accepted"
    progress["failures"]=failures;write_json(path,progress)
    if progress["status"]=="bounded_model_check_passed":
        e.update(status=progress["status"],kani_version=version.strip(),runs=progress["runs"]);write_json(out/"kani_evidence.json",e)
    print(json.dumps({"status":progress["status"],"selected":len(args.op)*len(args.variant),"failures":failures}),flush=True)
    if failures:raise RuntimeError("one or more memory-width cases unaccepted")

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--igata-bin",type=pathlib.Path,required=True);p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--compiler-source-revision");p.add_argument("--rustc",default="rustc")
    p.add_argument("--op",nargs="+",choices=OPS,default=list(OPS))
    p.add_argument("--variant",nargs="+",choices=NAMES,default=list(NAMES));p.add_argument("--run-kani",action="store_true")
    a=p.parse_args()
    if len(set(a.op))!=len(a.op) or len(set(a.variant))!=len(a.variant):raise ValueError("duplicate verification selection")
    e=prepare(a)
    if a.run_kani:verify(a,e)
if __name__=="__main__":main()
