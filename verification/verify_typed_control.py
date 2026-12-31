#!/usr/bin/env python3
"""Attach erased control/fuel annotations to admitted structured Wasm CFGs."""
from __future__ import annotations
import argparse,json,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from typed_control_wasm import decode,MAX_MODULE_BYTES,UnsupportedWasm
from verify_chain import HERE,DISPATCH_SIG,digest,function_parts,replace_once
from verify_i64 import verify
from verify_control import make_overlay as branch_overlay,tick_tail
from verify_countdown import overlay as countdown_overlay
from verify_typed_scalar import put
from verify_compare_convert import resource_gate

def bindings(lib,part,functions):
    _,exports=function_parts(lib,"fn export(name:&str)->Option<usize>")
    lines=exports.splitlines()
    expected={f'"{f.export}"=>Some({f.index}),' for f in functions}
    if lines[:1]!=["{match name{"] or lines[-1:]!=["_=>None}}"] or set(lines[1:-1])!=expected or len(lines[1:-1])!=len(expected):
        raise ValueError("unexpected control export lookup")
    m=re.search(r"static FUNCS:&\[Func\]=&\[\n(.*?)\n\];",lib,re.S)
    if not m:raise ValueError("missing generated function table")
    rows=m.group(1).splitlines()
    if len(rows)!=len(functions):raise ValueError("generated function count differs")
    targets={}
    for f,row in zip(functions,rows):
        m=re.fullmatch(r"Func::scalar\(1,1,(\d+),Some\(f(\d+)\)\),",row)
        if not m:raise ValueError("unexpected control function table row")
        slots,target=map(int,m.groups())
        if slots!=f.slots or target>f.index:raise ValueError("unexpected control frame/target")
        original=functions[target]
        if (original.kind,original.slots,original.body_sha256)!=(f.kind,f.slots,f.body_sha256):
            raise ValueError("wrong control body alias")
        targets[f.index]=target
    if any(targets[t]!=t for t in targets.values()):raise ValueError("chained control alias")
    if sorted(map(int,re.findall(r"pub fn f(\d+)\(",part)))!=sorted(set(targets.values())):
        raise ValueError("unexpected control dispatcher set")
    return {f.index:(function_parts(part,DISPATCH_SIG.replace("fn f0(",f"fn f{targets[f.index]}(",1)),
                     rows[f.index],targets[f.index]) for f in functions}

def binding_controls(lib,part,functions,bound):
    first=functions[0];_,row,target=bound[first.index]
    fmatch=re.search(r"static FUNCS:&\[Func\]=&\[\n(.*?)\n\];",lib,re.S)
    if fmatch is None:raise RuntimeError("control function table disappeared")
    rows=fmatch.group(1).splitlines()
    rows[first.index]=replace_once(row,f"Some(f{target})","Some(f999)")
    invalid_func=lib[:fmatch.start(1)]+"\n".join(rows)+lib[fmatch.end(1):]
    controls=[]
    for label,l,p in (
       ("wrong_export_index_rejected",replace_once(lib,f'"{first.export}"=>Some({first.index}),',f'"{first.export}"=>Some({len(functions)}),'),part),
       ("wrong_dispatcher_index_rejected",invalid_func,part),
       ("extra_dispatcher_rejected",lib,part+"\npub fn f999() {}\n")):
        try:bindings(l,p,functions)
        except ValueError:controls.append(label)
        else:raise RuntimeError("altered control binding accepted")
    return controls

def actual_overlay(f,target,signature,body,tail):
    if f.kind=="branch":
        # Reuse the erased exact branch annotation shape, but specialize
        # only the *specification* constants, never emitted Rust.
        # Split prefix from real body to avoid replacing emitted literals.
        raw=branch_overlay(signature,body,tail,"pub const WIDE:bool=false;")
        start=raw.index("pub open spec fn taken(")
        end=raw.index(signature.split("->Result")[0],start)
        specs=raw[start:end].replace("41u64","@TAKEN@").replace("7u64","@NOTTAKEN@")
        specs=specs.replace("@TAKEN@",f"{f.taken}u64").replace("@NOTTAKEN@",f"{f.not_taken}u64")
        raw=raw[:start]+specs+raw[end:]
        raw=replace_once(raw,"wasm_br_if(raw_slot_i32(old(x)@[0]))",
                         f"wasm_br_if_constants(raw_slot_i32(old(x)@[0]),{f.taken}u32,{f.not_taken}u32)")
        raw=replace_once(raw,"lemma_wasm_br_if(raw_slot_i32(raw));",
                         f"lemma_wasm_br_if_constants(raw_slot_i32(raw),{f.taken}u32,{f.not_taken}u32);")
        raw=replace_once(raw,"lemma_br_if_transition(raw_slot_i32(raw), store);",
                         f"lemma_br_if_constants_transition(raw_slot_i32(raw),{f.taken}u32,{f.not_taken}u32,store);")
        raw=replace_once(raw,"let result = f0(rt, x, hi, 0usize, base);",f"let result = f{target}(rt, x, hi, 0usize, base);")
    else:
        raw=countdown_overlay(signature,body,tail,"pub const WIDE:bool=false;")
        raw=replace_once(raw,"f0(rt, x, hi, 0usize, base)",f"f{target}(rt, x, hi, 0usize, base)")
    return replace_once(raw,"mod wasm_semantics;\nuse wasm_semantics::*;",
                        "extern crate typed_control_spec;\nuse typed_control_spec::wasm_semantics::*;\nuse typed_control_spec::wasm_branch_constants::*;")

def candidates(f,signature,body):
    if f.kind=="branch":
        return {"positive":body,
          "wrong_value":replace_once(body,f"x[1]={f.taken}u64;",f"x[1]={f.taken^1}u64;"),
          "wrong_fuel":replace_once(body,"rt.tick(4)?;","rt.tick(3)?;")}
    return {"positive":body,
        "wrong_value":replace_once(body,"wrapping_add(1u64 as u32)","wrapping_add(2u64 as u32)"),
        "wrong_fuel":replace_once(body,"rt.limits.fuel-=extra*12;","rt.limits.fuel-=extra*11;")}

def check_verus(verus,flags,file,kind,case,timeout):
    if case=="positive":return verify(verus,[*flags,file.name],file.parent,file.with_suffix(".log"),None,timeout)
    p=subprocess.run([str(verus),*flags,file.name],cwd=file.parent,timeout=timeout,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    file.with_suffix(".log").write_text(p.stdout);print(p.stdout,end="")
    m=re.search(r"verification results:: (\d+) verified, (\d+) errors",p.stdout)
    diagnostics=[x for x in re.findall(r"^error: (.+)$",p.stdout,re.M) if not x.startswith("aborting due to")]
    expected=({"loop invariant not satisfied","postcondition not satisfied"} if kind=="branch" else
        {"invariant not satisfied at end of loop body"} if case=="wrong_value" else {"invariant not satisfied before loop"})
    marker=("partial_slots(entry, x@, branch_value(entry))" if kind=="branch" else
        "x@[1] as int == batch_count + batch_iter.index()" if case=="wrong_value" else
        "rt.limits.fuel as int == fuel0 as int - 4 - 12 * (batch_count + extra as int + 1)")
    if (p.returncode!=1 or m is None or int(m.group(2))!=1 or set(diagnostics)!=expected or
        len(diagnostics)!=len(expected) or file.name not in p.stdout or marker not in p.stdout):
        raise RuntimeError("control negative did not reject its exact proof obligation")
    return {"exit":p.returncode,"verified":int(m.group(1)),"errors":int(m.group(2)),
        "diagnostics":diagnostics,"expected_diagnostic":sorted(expected),"marker":marker,"log_sha256":digest(p.stdout.encode())}

def run(a):
    out=a.output.resolve();out.mkdir(parents=True,exist_ok=False);raw=None
    try:
        if a.input_wasm.stat().st_size>MAX_MODULE_BYTES:raise UnsupportedWasm("module too large")
        raw=a.input_wasm.read_bytes();rows=decode(raw)
    except UnsupportedWasm as exc:
        put(out/"unsupported.json",{"status":"unsupported_input","reason":str(exc),"input_sha256":digest(raw) if raw is not None else None,
            "compiler_invoked":False,"solver_invoked":False});return 2
    (out/"input.wasm").write_bytes(raw)
    put(out/"decoded.json",{"input_sha256":digest(raw),"functions":[f.record() for f in rows]})
    resource_gate(a,out,"actual control artifact generation")
    guest=out/"guest"
    subprocess.run([str(a.igata_bin),"compile",str(out/"input.wasm"),"-o",str(guest)],check=True,timeout=a.timeout)
    files=("src/part0.rs","src/runtime.rs","src/lib.rs","Cargo.toml")
    try:
        data={n:(guest/n).read_bytes() for n in files}
        if list((guest/"src").glob("part*.rs"))!=[guest/"src/part0.rs"]:raise ValueError("unsupported generated part shape")
        part,lib,runtime=[data[n].decode() for n in ("src/part0.rs","src/lib.rs","src/runtime.rs")]
        if lib.count("pub const WIDE:bool=false;")!=1:raise ValueError("unsupported wide slot configuration")
        bound=bindings(lib,part,rows);whole,tail=tick_tail(runtime)
        controls=binding_controls(lib,part,rows,bound)
        e={"status":"prepared_not_verified","scope":"admitted exact branch/countdown CFG, actual emitted dispatchers with erased invariants, modeled deterministic fuel tail only",
            "input_sha256":digest(raw),"decoded_sha256":digest((out/"decoded.json").read_bytes()),
            "binding_negative_controls":controls,"compiler_sha256":digest(a.igata_bin.read_bytes()),
            "ordinary_generated_hashes":{n:digest(b) for n,b in data.items()},
            "independent_semantics_sha256":digest(a.semantics.read_bytes()),
            "branch_constants_semantics_sha256":digest(a.branch_semantics.read_bytes()),
            "native_tick_sha256":digest(whole.encode()),"native_tick_tail_sha256":digest(tail.encode()),"functions":[]}
        for f in rows:
            (sig,body),row,target=bound[f.index]
            case=out/f"f{f.index}";case.mkdir()
            hashes={}
            for name,actual in candidates(f,sig,body).items():
                p=case/(name+".rs");p.write_text(actual_overlay(f,target,sig,actual,tail));hashes[name]=digest(p.read_bytes())
            e["functions"].append({**f.record(),"dispatcher_index":target,"func_entry":row,"actual_dispatch_sha256":digest(body.encode()),"candidates":hashes})
        put(out/"evidence.json",e)
    except (ValueError,FileNotFoundError) as exc:
        put(out/"unsupported_output.json",{"status":"generated_output_unverified","reason":str(exc),"input_sha256":digest(raw),
            "compiler_invoked":True,"solver_invoked":False});return 3
    if a.prepare_only:return 0
    model=out/"source-model";model.mkdir()
    (model/"wasm_semantics.rs").write_bytes(a.semantics.read_bytes())
    (model/"wasm_branch_constants.rs").write_bytes(a.branch_semantics.read_bytes())
    (model/"typed_control_spec.rs").write_text("pub mod wasm_semantics;\npub mod wasm_branch_constants;\n")
    flags=["--crate-type","lib","--num-threads","1","--no-cheating"]
    resource_gate(a,out,"independent control source export")
    e["source_export"]=verify(a.verus,[*flags,"--crate-name","typed_control_spec","--export","typed_control_spec.vir","--compile",
        "-o","libtyped_control_spec.rlib","typed_control_spec.rs"],model,model/"export.log",None,a.timeout)
    exported={n:digest((model/n).read_bytes()) for n in ("typed_control_spec.vir","libtyped_control_spec.rlib")}
    e["source_artifacts"]=exported
    imports=[*flags,"--import",f"typed_control_spec={model/'typed_control_spec.vir'}","--extern",f"typed_control_spec={model/'libtyped_control_spec.rlib'}"]
    e["verifier_version"]=subprocess.check_output([str(a.verus),"--version"],text=True).strip()
    for row in e["functions"]:
        row["results"]={}
        for name,h in row["candidates"].items():
            resource_gate(a,out,f"f{row['index']}/{name}")
            file=out/f"f{row['index']}"/(name+".rs")
            if digest(file.read_bytes())!=h or any(digest((model/n).read_bytes())!=v for n,v in exported.items()):
                raise RuntimeError("control candidate/source identity changed")
            r=check_verus(a.verus,imports,file,row["kind"],name,a.timeout)
            if name!="positive" and r["verified"]!=row["results"]["positive"]["verified"]-1:
                raise RuntimeError("control negative proof function count differs")
            row["results"][name]=r;put(out/"evidence.json",e)
    if any((guest/n).read_bytes()!=b for n,b in data.items()):raise RuntimeError("ordinary generated control guest changed")
    e["status"]="verified_named_typed_control_artifact";put(out/"evidence.json",e);print(json.dumps(e,indent=2))
    return 0

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--input-wasm",type=pathlib.Path,required=True)
    p.add_argument("--igata-bin",type=pathlib.Path,required=True)
    p.add_argument("--semantics",type=pathlib.Path,default=HERE/"wasm_semantics.rs")
    p.add_argument("--branch-semantics",type=pathlib.Path,default=HERE/"wasm_branch_constants.rs")
    p.add_argument("--verus",type=pathlib.Path);p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--prepare-only",action="store_true");p.add_argument("--timeout",type=int,default=120)
    p.add_argument("--min-free-bytes",type=int,default=0);p.add_argument("--pause-file",type=pathlib.Path)
    a=p.parse_args()
    for n in ("input_wasm","igata_bin","semantics","branch_semantics","output"):
        setattr(a,n,getattr(a,n).resolve())
    if not a.prepare_only and a.verus is None:p.error("--verus required unless --prepare-only")
    if a.verus is not None:a.verus=a.verus.resolve()
    if a.pause_file is not None:a.pause_file=a.pause_file.resolve()
    raise SystemExit(run(a))
if __name__=="__main__":main()
