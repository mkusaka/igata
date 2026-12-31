#!/usr/bin/env python3
"""Attach real actual memory/global state contracts to admitted Wasm input.

Separately verify the original stateful source shape and actual generated
dispatcher, typed export wrapper and reachable modeled native memory helpers.
"""
from __future__ import annotations
import argparse,json,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from typed_store_wasm import decode,MAX_MODULE_BYTES,UnsupportedWasm
from verify_chain import HERE,DISPATCH_SIG,digest,function_parts,replace_once
from verify_control import tick_tail
from verify_i64 import verify
from verify_global import overlay as global_overlay
from verify_memory import native_overlay,contract_signature,annotate_dispatch,SPEC,DISPATCH_CONTRACT,BRIDGE,check_result
from verify_typed_scalar import put
from verify_compare_convert import resource_gate

def bindings(lib,part,module):
    funcs=module.functions
    _,export=function_parts(lib,"fn export(name:&str)->Option<usize>")
    lines=export.splitlines();wanted={f'"{f.export}"=>Some({f.index}),' for f in funcs}
    if lines[:1]!=["{match name{"] or lines[-1:]!=["_=>None}}"] or set(lines[1:-1])!=wanted or len(lines[1:-1])!=len(wanted):
        raise ValueError("actual export table does not match independent module")
    m=re.search(r"static FUNCS:&\[Func\]=&\[\n(.*?)\n\];",lib,re.S)
    if not m:raise ValueError("generated stateful function table absent")
    rows=m.group(1).splitlines()
    if len(rows)!=len(funcs):raise ValueError("unexpected stateful function count")
    targets={};wrappers={}
    for f,row in zip(funcs,rows):
        m=re.fullmatch(r"Func::scalar\((\d+),1,(\d+),Some\(f(\d+)\)\),",row)
        if not m:raise ValueError("unexpected stateful function row")
        arity,slots,target=map(int,m.groups())
        if arity!=f.arity or slots!=f.slots or target>f.index:raise ValueError("unexpected generated frame/dispatcher target")
        src=funcs[target]
        if (src.body_sha256,src.kind,src.slots,src.arity)!=(f.body_sha256,f.kind,f.slots,f.arity):
            raise ValueError("unexpected stateful function alias")
        targets[f.index]=target
        args=",".join(f"a{i}:i32" for i in range(arity))
        passed="".join(f"a{i} as u32 as u64," for i in range(arity))
        sig=f"pub fn export_{f.export}(&mut self,{args})->Result<i32,Trap>"
        wrapper=function_parts(lib,sig)
        expected=f"{{let v=self.execute({f.index},&[{passed}])?;Ok(v[0] as i32)}}"
        if wrapper[1]!=expected:raise ValueError("typed export raw ABI/execute index mismatch")
        wrappers[f.index]=digest("".join(wrapper).encode())
    if any(targets[t]!=t for t in targets.values()):raise ValueError("unexpected chained stateful alias")
    if sorted(map(int,re.findall(r"pub fn f(\d+)\(",part)))!=sorted(set(targets.values())):
        raise ValueError("unexpected stateful dispatcher set")
    result={}
    for f in funcs:
        t=targets[f.index]
        result[f.index]=(function_parts(part,DISPATCH_SIG.replace("fn f0(",f"fn f{t}(",1)),rows[f.index],t,wrappers[f.index])
    return result

def binding_controls(lib,part,module,bound):
    f=module.functions[0];_,row,target,_=bound[f.index]
    marker=re.search(r"static FUNCS:&\[Func\]=&\[\n(.*?)\n\];",lib,re.S)
    if marker is None:raise RuntimeError("generated stateful function mapping vanished")
    rows=marker.group(1).splitlines()
    rows[f.index]=replace_once(row,f"Some(f{target})","Some(f999)")
    altered=lib[:marker.start(1)]+"\n".join(rows)+lib[marker.end(1):]
    passed="".join(f"a{i} as u32 as u64," for i in range(f.arity))
    old=f"{{let v=self.execute({f.index},&[{passed}])?;Ok(v[0] as i32)}}"
    wrong=f"{{let v=self.execute(999,&[{passed}])?;Ok(v[0] as i32)}}"
    cases=[
        ("wrong_export_index_rejected",replace_once(lib,f'"{f.export}"=>Some({f.index}),',f'"{f.export}"=>Some(999),'),part),
        ("wrong_func_target_rejected",altered,part),
        ("wrong_typed_export_execute_rejected",replace_once(lib,old,wrong),part),
        ("extra_dispatcher_rejected",lib,part+"\npub fn f999() {}\n")]
    accepted=[]
    for name,l,p in cases:
        try:bindings(l,p,module)
        except ValueError:accepted.append(name)
        else:raise RuntimeError("altered stateful ABI/dispatch binding was accepted")
    return accepted

def overlays(kind,target,sig,body,runtime,tail,source_crate):
    if kind=="memory_roundtrip":
        native,helpers=native_overlay(runtime,tail)
        bridge=replace_once(BRIDGE,"let result = f0(rt,x,hi,0usize,base);",f"let result = f{target}(rt,x,hi,0usize,base);")
        raw=native+"\npub const WIDE:bool=false;\n"+SPEC+contract_signature(sig,
          "->Result<Step,Trap>","->(result: Result<Step, Trap>)",DISPATCH_CONTRACT,annotate_dispatch(body))+bridge+"\n}\n"
    else:
        raw=global_overlay(sig,body,tail,"pub const WIDE:bool=false;")
        raw=replace_once(raw,"let result = f0(rt, x, hi, 0usize, base);",f"let result = f{target}(rt, x, hi, 0usize, base);")
        helpers={}
    raw=replace_once(raw,"mod wasm_semantics;\nuse wasm_semantics::*;",
                     f"extern crate {source_crate};\nuse {source_crate}::wasm_semantics::*;")
    return raw,helpers

def candidate_bodies(kind,body):
    if kind=="memory_roundtrip":
        return {"positive":body,
             "wrong_store":replace_once(body,"Runtime::store_u32_to(span2,0,0,x[3])?;","Runtime::store_u32_to(span2,0,0,x[3]^1)?;"),
             "wrong_fuel":replace_once(body,"rt.tick(5)?;","rt.tick(4)?;")}
    return {"positive":body,
        "wrong_global":replace_once(body,"rt.globals[0]=x[1];","rt.globals[0]=x[1]^1;"),
        "wrong_fuel":replace_once(body,"rt.tick(3)?;","rt.tick(2)?;")}

def reused_source(a):
    if a.source_proof is None:return None
    proof=a.source_proof;receipt=proof/"evidence.json";e=json.loads(receipt.read_text())
    if e["status"]!="verified_named_typed_control_artifact" or e["source_export"]["exit"]!=0 or e["source_export"]["errors"]!=0 or not e["source_export"]["verified"]:
        raise RuntimeError("prior independent source export not verified")
    model=proof/"source-model"
    arts=e["source_artifacts"]
    if set(arts)!={"typed_control_spec.vir","libtyped_control_spec.rlib"} or any(digest((model/n).read_bytes())!=h for n,h in arts.items()):
        raise RuntimeError("prior independent source artifact changed")
    if digest((model/"wasm_semantics.rs").read_bytes())!=e["independent_semantics_sha256"]:
        raise RuntimeError("prior independent source digest changed")
    return model,"typed_control_spec",arts,e["independent_semantics_sha256"],e["source_export"],digest(receipt.read_bytes())

def check_candidate(a,flags,file,kind,name):
    if kind=="memory_roundtrip":
        p=subprocess.run([str(a.verus),*flags,file.name],cwd=file.parent,timeout=a.timeout,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
        print(p.stdout,end="");file.with_suffix(".log").write_text(p.stdout)
        return check_result(p.returncode,p.stdout,file.name,name)
    if name=="positive":return verify(a.verus,[*flags,file.name],file.parent,file.with_suffix(".log"),None,a.timeout)
    marker="rt.globals@ == written_globals(entry_globals, entry[0])"
    return verify(a.verus,[*flags,file.name],file.parent,file.with_suffix(".log"),
        ("invariant not satisfied at end of loop body",marker,1),a.timeout)

def run(a):
    out=a.output.resolve();out.mkdir(parents=True,exist_ok=False);raw=None
    try:
        if a.input_wasm.stat().st_size>MAX_MODULE_BYTES:raise UnsupportedWasm("module exceeds proof input bound")
        raw=a.input_wasm.read_bytes();module=decode(raw)
    except UnsupportedWasm as exc:
        put(out/"unsupported.json",{"status":"unsupported_input","reason":str(exc),"input_sha256":None if raw is None else digest(raw),
           "compiler_invoked":False,"solver_invoked":False});return 2
    (out/"input.wasm").write_bytes(raw);put(out/"decoded.json",module.record())
    reused=reused_source(a)
    source_crate=reused[1] if reused else "typed_store_spec"
    semantics_sha=reused[3] if reused else digest(a.semantics.read_bytes())
    resource_gate(a,out,"actual stateful guest generation")
    guest=out/"guest"
    subprocess.run([str(a.igata_bin),"compile",str(out/"input.wasm"),"-o",str(guest)],check=True,timeout=a.timeout)
    files=("src/part0.rs","src/runtime.rs","src/lib.rs","Cargo.toml")
    try:
        data={n:(guest/n).read_bytes() for n in files}
        if list((guest/"src").glob("part*.rs"))!=[guest/"src/part0.rs"]:raise ValueError("unsupported stateful emitted layout")
        part,lib,runtime=[data[n].decode() for n in ("src/part0.rs","src/lib.rs","src/runtime.rs")]
        if lib.count("pub const WIDE:bool=false;")!=1:raise ValueError("unsupported stateful wide slot configuration")
        bound=bindings(lib,part,module);controls=binding_controls(lib,part,module,bound);whole,tail=tick_tail(runtime)
        e={"status":"prepared_not_verified","scope":"actual admitted typed i32 memory or global roundtrip dispatcher, exact export ABI projection, per-invocation modeled state/fuel; resource initialization and native link/host refinement separate",
           "input_sha256":digest(raw),"decoded_sha256":digest((out/"decoded.json").read_bytes()),
           "module":module.record(),"compiler_sha256":digest(a.igata_bin.read_bytes()),"source_crate":source_crate,
           "independent_semantics_sha256":semantics_sha,"ordinary_generated_hashes":{n:digest(b) for n,b in data.items()},
           "native_tick_sha256":digest(whole.encode()),"native_tick_tail_sha256":digest(tail.encode()),
           "binding_negative_controls":controls,"functions":[],"dispatchers":{}}
        for f in module.functions:
            (sig,body),row,target,wrapper=bound[f.index]
            e["functions"].append({**f.record(),"dispatcher_index":target,"func_entry":row,"actual_dispatch_sha256":digest(body.encode()),
                                    "typed_export_wrapper_sha256":wrapper})
            key=str(target)
            if key in e["dispatchers"]:continue
            case=out/f"f{target}";case.mkdir();hashes={}
            for name,actual in candidate_bodies(f.kind,body).items():
                source,helpers=overlays(f.kind,target,sig,actual,runtime,tail,source_crate)
                file=case/(name+".rs");file.write_text(source);hashes[name]=digest(file.read_bytes())
            e["dispatchers"][key]={"candidates":hashes,"native_helper_hashes":helpers,"actual_dispatch_sha256":digest(body.encode())}
        put(out/"evidence.json",e)
    except (ValueError,FileNotFoundError) as exc:
        put(out/"unsupported_output.json",{"status":"generated_output_unverified","reason":str(exc),"input_sha256":digest(raw),
            "compiler_invoked":True,"solver_invoked":False});return 3
    if a.prepare_only:return 0
    flags=["--crate-type","lib","--num-threads","1","--no-cheating"]
    if reused:
        model,_,arts,_,source_result,receipt_hash=reused
        e["source_export"]=source_result;e["reused_verified_source_receipt_sha256"]=receipt_hash
    else:
        model=out/"source-model";model.mkdir()
        (model/"wasm_semantics.rs").write_bytes(a.semantics.read_bytes())
        (model/"typed_store_spec.rs").write_text("pub mod wasm_semantics;\n")
        resource_gate(a,out,"source semantics export")
        e["source_export"]=verify(a.verus,[*flags,"--crate-name",source_crate,"--export",source_crate+".vir","--compile",
            "-o","lib"+source_crate+".rlib","typed_store_spec.rs"],model,model/"export.log",None,a.timeout)
        arts={n:digest((model/n).read_bytes()) for n in (source_crate+".vir","lib"+source_crate+".rlib")}
    e["source_artifacts"]=arts
    e["verifier_version"]=subprocess.check_output([str(a.verus),"--version"],text=True).strip()
    imports=[*flags,"--import",f"{source_crate}={model/(source_crate+'.vir')}",
             "--extern",f"{source_crate}={model/('lib'+source_crate+'.rlib')}"]
    for target,row in e["dispatchers"].items():
        row["results"]={}
        for name,h in row["candidates"].items():
            resource_gate(a,out,f"f{target}/{name}")
            file=out/f"f{target}"/(name+".rs")
            if digest(file.read_bytes())!=h or any(digest((model/n).read_bytes())!=v for n,v in arts.items()):
                raise RuntimeError("stateful actual candidate/source export changed")
            actual=check_candidate(a,imports,file,module.kind,name)
            if name!="positive" and actual["verified"]!=row["results"]["positive"]["verified"]-1:
                raise RuntimeError("stateful negative proof function count mismatch")
            row["results"][name]=actual;put(out/"evidence.json",e)
    if any((guest/n).read_bytes()!=b for n,b in data.items()):raise RuntimeError("proof changed ordinary stateful guest")
    e["status"]="verified_named_typed_store_artifact";put(out/"evidence.json",e);print(json.dumps(e,indent=2));return 0

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--input-wasm",type=pathlib.Path,required=True);p.add_argument("--igata-bin",type=pathlib.Path,required=True)
    p.add_argument("--semantics",type=pathlib.Path,default=HERE/"wasm_semantics.rs")
    p.add_argument("--source-proof",type=pathlib.Path,help="reuse the identity-pinned verified typed-control source model export")
    p.add_argument("--verus",type=pathlib.Path);p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--prepare-only",action="store_true");p.add_argument("--timeout",type=int,default=120)
    p.add_argument("--min-free-bytes",type=int,default=0);p.add_argument("--pause-file",type=pathlib.Path)
    a=p.parse_args()
    for n in ("input_wasm","igata_bin","semantics","source_proof","verus","output","pause_file"):
        if getattr(a,n) is not None:setattr(a,n,getattr(a,n).resolve())
    if not a.prepare_only and a.verus is None:p.error("--verus required unless --prepare-only")
    raise SystemExit(run(a))
if __name__=="__main__":main()
