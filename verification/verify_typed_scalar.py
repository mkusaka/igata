#!/usr/bin/env python3
"""Automatically attach proof contracts to an independently admitted Wasm module.

This is a real arbitrary-input entry point limited to the explicitly typed
scalar decoder's domain, not a general compiler proof. Unsupported input
is rejected before the compiler or solver is invoked.
"""
from __future__ import annotations
import argparse,json,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from typed_scalar_wasm import UnsupportedWasm,decode,MAX_MODULE_BYTES
from verify_chain import HERE,DISPATCH_SIG,digest,function_parts,replace_once
from verify_i64 import native_prefix,verify
from verify_compare_convert import OPS,make_overlay,mutate,resource_gate

def put(path,data):
    tmp=path.with_suffix(path.suffix+".tmp")
    tmp.write_text(json.dumps(data,indent=2)+"\n");tmp.replace(path)

def checked_bindings(lib,part,functions):
    # Verify the complete emitted export and FUNCS mapping, not only a
    # convenient selected function with an appealing body.
    _,exports=function_parts(lib,"fn export(name:&str)->Option<usize>")
    entries=exports.splitlines()
    if entries[:1]!=["{match name{"] or entries[-1:]!=["_=>None}}"]:
        raise ValueError("unfamiliar generated export lookup")
    expected_exports={f'"{f.export}"=>Some({f.index}),' for f in functions}
    if set(entries[1:-1])!=expected_exports or len(entries[1:-1])!=len(expected_exports):
        raise ValueError("actual export mapping differs from independent source")
    m=re.search(r"static FUNCS:&\[Func\]=&\[\n(.*?)\n\];",lib,re.S)
    if not m:raise ValueError("missing generated FUNC table")
    rows=m.group(1).splitlines()
    if len(rows)!=len(functions):raise ValueError("generated FUNC count differs")
    targets={}
    for f,row in zip(functions,rows):
        parsed=re.fullmatch(r"Func::scalar\((\d+),1,(\d+),Some\(f(\d+)\)\),",row)
        if not parsed:raise ValueError("unfamiliar generated scalar FUNC row")
        arity,slots,target=map(int,parsed.groups())
        if arity!=f.arity or slots!=2*f.arity or target>f.index:
            raise ValueError("generated FUNC arity/slots/target outside admitted domain")
        referenced=functions[target]
        # Igata may deduplicate identical Wasm function bodies. Validate
        # this alias independently from source type and exact original
        # instruction bytes; never accept a merely plausible target.
        if (referenced.canonical_op,referenced.body_sha256,referenced.input_bits,referenced.result_bits,referenced.arity) != (
            f.canonical_op,f.body_sha256,f.input_bits,f.result_bits,f.arity):
            raise ValueError("deduplicated dispatcher target differs in independent type/body")
        targets[f.index]=target
    if any(targets[target]!=target for target in targets.values()):
        raise ValueError("unsupported chained dispatcher alias")
    indices=[int(n) for n in re.findall(r"pub fn f(\d+)\(",part)]
    if sorted(indices)!=sorted(set(targets.values())):
        raise ValueError("unexpected generated dispatcher set")
    bindings={}
    for f,row in zip(functions,rows):
        if f.canonical_op not in OPS:
            raise ValueError("decoder/contract registry mismatch")
        _,bits,result,arity,_,_,_=OPS[f.canonical_op]
        if (bits,result,arity)!=(f.input_bits,f.result_bits,f.arity):
            raise ValueError("decoder/contract type mismatch")
        target=targets[f.index]
        sig=DISPATCH_SIG.replace("fn f0(","fn f"+str(target)+"(",1)
        bindings[f.index]=(function_parts(part,sig),f'"{f.export}"=>Some({f.index}),',row,target)
    return bindings

def bind_controls(lib,part,functions,bindings):
    # Deliberate malformed output identities must fail before a solver
    # even sees the overlay. They are not ordinary proof negative results.
    f=functions[0];_,export,row,target=bindings[f.index]
    marker0=re.search(r"static FUNCS:&\[Func\]=&\[\n(.*?)\n\];",lib,re.S)
    if marker0 is None:raise RuntimeError("FUNC binding disappeared")
    rows0=marker0.group(1).splitlines()
    rows0[f.index]=replace_once(rows0[f.index],f"Some(f{target})","Some(f999)")
    altered0=lib[:marker0.start(1)]+"\n".join(rows0)+lib[marker0.end(1):]
    cases=[("wrong_export_index_rejected",replace_once(lib,export,f'"{f.export}"=>Some({len(functions)}),'),part),
           ("wrong_func_target_rejected",altered0,part),
           ("extra_dispatcher_rejected",lib,part+"\npub fn f999() {}\n")]
    # An aliased FUNC row may be text-identical to its canonical FUNC
    # row. Mutate by validated row index, not ambiguous textual replace.
    alias=next((item for item in functions if bindings[item.index][3]!=item.index),None)
    if alias is not None:
        alternative=next((item for item in functions if item.body_sha256!=alias.body_sha256),None)
        if alternative is not None:
            marker=re.search(r"static FUNCS:&\[Func\]=&\[\n(.*?)\n\];",lib,re.S)
            if marker is None:raise RuntimeError("FUNC binding disappeared")
            table=marker.group(1).splitlines()
            table[alias.index]=replace_once(table[alias.index],f"Some(f{bindings[alias.index][3]})",f"Some(f{alternative.index})")
            altered=lib[:marker.start(1)]+"\n".join(table)+lib[marker.end(1):]
            cases.append(("wrong_deduplicated_alias_rejected",altered,part))
    controls=[]
    for label,candidate_lib,candidate_part in cases:
        try:checked_bindings(candidate_lib,candidate_part,functions)
        except ValueError:controls.append(label)
        else:raise RuntimeError("incorrect generated binding was accepted")
    return controls

def run(args):
    out=args.output.resolve();out.mkdir(parents=True,exist_ok=False)
    source=args.input_wasm
    # Record out-of-domain input distinctly from failed verification.
    raw=None
    try:
        if source.stat().st_size>MAX_MODULE_BYTES:raise UnsupportedWasm("module exceeds decoder byte limit")
        raw=source.read_bytes();functions=decode(raw)
    except UnsupportedWasm as exc:
        put(out/"unsupported.json",{"status":"unsupported_input","reason":str(exc),
            "input_bytes":source.stat().st_size,"input_sha256":None if raw is None else digest(raw),
            "compiler_invoked":False,"solver_invoked":False})
        print("UNSUPPORTED INPUT:",exc);return 2
    (out/"input.wasm").write_bytes(raw)
    decoded={"status":"admitted_typed_scalar_subset","input_sha256":digest(raw),
        "functions":[f.record() for f in functions]}
    put(out/"decoded.json",decoded)
    resource_gate(args,out,"actual compiler generation")
    guest=out/"guest"
    subprocess.run([str(args.igata_bin),"compile",str(out/"input.wasm"),"-o",str(guest)],check=True,timeout=args.timeout)
    paths={n:guest/n for n in ("src/part0.rs","src/runtime.rs","src/lib.rs","Cargo.toml")}
    try:
        data={n:p.read_bytes() for n,p in paths.items()}
        if list((guest/"src").glob("part*.rs"))!=[guest/"src/part0.rs"]:
            raise ValueError("combined generated part layout unsupported")
        lib=data["src/lib.rs"].decode();part=data["src/part0.rs"].decode();runtime=data["src/runtime.rs"].decode()
        wide=re.findall(r"pub const WIDE:bool=false;",lib)
        if len(wide)!=1:raise ValueError("unsupported emitted wide slots")
        bindings=checked_bindings(lib,part,functions)
        controls=bind_controls(lib,part,functions,bindings)
        semantics=args.semantics.read_bytes()
        prefix,tick_whole,tick_body=native_prefix(runtime)
        manifest={"status":"prepared_not_verified","scope":"independently decoded arbitrary-input typed scalar modules: direct exported one-op compare/conversion functions only; actual dispatcher/mapping and deterministic tick projection verified separately; no general compiler/control/host refinement",
            "input_sha256":digest(raw),"decoded_sha256":digest((out/"decoded.json").read_bytes()),
            "compiler_sha256":digest(args.igata_bin.read_bytes()),"independent_semantics_sha256":digest(semantics),
            "part_sha256":digest(data["src/part0.rs"]),"runtime_sha256":digest(data["src/runtime.rs"]),
            "lib_sha256":digest(data["src/lib.rs"]),"manifest_sha256":digest(data["Cargo.toml"]),
            "native_tick_sha256":digest(tick_whole.encode()),"native_tick_tail_sha256":digest(tick_body.encode()),
            "binding_negative_controls":controls,"distinct_dispatchers":len(set(row[3] for row in bindings.values())),"functions":[]}
        for f in functions:
            disp,export,row,target=bindings[f.index]
            case=out/f"f{f.index}";case.mkdir()
            candidates={"positive":disp,"wrong_value":mutate(disp,f.arity),
                "wrong_fuel":(disp[0],replace_once(disp[1],"rt.tick(1)?;","rt.tick(0)?;"))}
            hashes={}
            for name,d in candidates.items():
                source=make_overlay(f.canonical_op,target,prefix,d,wide[0])
                file=case/f"{name}.rs";file.write_text(source);hashes[name]=digest(file.read_bytes())
            manifest["functions"].append({**f.record(),"export_lookup":export,"func_entry":row,"dispatcher_index":target,
                "actual_dispatch_sha256":digest(disp[1].encode()),"proof_candidates_sha256":hashes})
        if any(paths[n].read_bytes()!=b for n,b in data.items()):raise RuntimeError("ordinary artifact changed by annotation preparation")
        put(out/"evidence.json",manifest)
    except (ValueError, FileNotFoundError) as exc:
        put(out/"unsupported_output.json",{"status":"generated_output_unverified","reason":str(exc),
            "compiler_invoked":True,"solver_invoked":False,"input_sha256":digest(raw)})
        print("UNSUPPORTED GENERATED OUTPUT:",exc);return 3
    if args.prepare_only:
        print(json.dumps(manifest,indent=2));return 0
    resource_gate(args,out,"source specification export")
    producer=out/"source-model";producer.mkdir();(producer/"wasm_semantics.rs").write_bytes(semantics)
    flags=["--crate-type","lib","--num-threads","1","--no-cheating"]
    manifest["source_semantics_export"]=verify(args.verus,[*flags,"--crate-name","wasm_semantics","--export","wasm_semantics.vir",
        "--compile","-o","libwasm_semantics.rlib","wasm_semantics.rs"],producer,producer/"export.log",None,args.timeout)
    exports={n:digest((producer/n).read_bytes()) for n in ("wasm_semantics.vir","libwasm_semantics.rlib")}
    manifest["source_semantics_artifacts"]=exports
    manifest["verifier_version"]=subprocess.check_output([str(args.verus),"--version"],text=True).strip()
    expected={"positive":None,"wrong_value":("invariant not satisfied at end of loop body","partial_slots(entry,x@)",1),
        "wrong_fuel":("postcondition not satisfied","operation_outcome(old(x)@,final(x)@,old(rt).limits.fuel",2)}
    put(out/"evidence.json",manifest)
    for row in manifest["functions"]:
        case=out/f"f{row['index']}";results={}
        for name,h in row["proof_candidates_sha256"].items():
            resource_gate(args,out,f"f{row['index']}/{name}")
            file=case/f"{name}.rs"
            if digest(file.read_bytes())!=h or any(digest((producer/n).read_bytes())!=v for n,v in exports.items()):
                raise RuntimeError("proof candidate/source export identity changed")
            results[name]=verify(args.verus,[*flags,"--import",f"wasm_semantics={producer/'wasm_semantics.vir'}",
                "--extern",f"wasm_semantics={producer/'libwasm_semantics.rlib'}",file.name],
                case,file.with_suffix(".log"),expected[name],args.timeout)
            if name!="positive" and results[name]["verified"]!=results["positive"]["verified"]-1:
                raise RuntimeError("negative not exact failed proof function")
            row["results"]=results;put(out/"evidence.json",manifest)
    if any(paths[n].read_bytes()!=b for n,b in data.items()):raise RuntimeError("ordinary artifact changed")
    manifest["status"]="verified_named_typed_scalar_artifact"
    put(out/"evidence.json",manifest);print(json.dumps(manifest,indent=2));return 0
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--input-wasm",type=pathlib.Path,required=True)
    p.add_argument("--igata-bin",type=pathlib.Path,required=True)
    p.add_argument("--semantics",type=pathlib.Path,default=HERE/"wasm_semantics.rs")
    p.add_argument("--verus",type=pathlib.Path)
    p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--prepare-only",action="store_true")
    p.add_argument("--min-free-bytes",type=int,default=0)
    p.add_argument("--pause-file",type=pathlib.Path)
    p.add_argument("--timeout",type=int,default=120)
    a=p.parse_args()
    a.input_wasm=a.input_wasm.resolve(strict=True)
    a.igata_bin=a.igata_bin.resolve(strict=True)
    a.semantics=a.semantics.resolve(strict=True)
    if not a.prepare_only and a.verus is None:p.error("--verus is required unless --prepare-only")
    if a.verus is not None:a.verus=a.verus.resolve(strict=True)
    if a.pause_file is not None:a.pause_file=a.pause_file.resolve()
    raise SystemExit(run(a))
if __name__=="__main__":main()
