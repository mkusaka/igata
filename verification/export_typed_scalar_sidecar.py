#!/usr/bin/env python3
"""Export one actual generated typed-scalar contract as reusable proof metadata.

Reconstruct the selected exact overlay from verified source/guest identities,
reprove on export, and recheck source-free downstream import. The sidecar is
not normal Cargo dependency or proof of native Instance::invoke.
"""
from __future__ import annotations
import argparse,json,pathlib,subprocess,sys,types
sys.dont_write_bytecode=True
from typed_scalar_wasm import decode
from verify_chain import digest
from verify_i64 import native_prefix,verify
from verify_compare_convert import make_overlay,resource_gate
from verify_typed_scalar import checked_bindings,put
from consume_typed_scalar_sidecar import ARTIFACTS,GUEST_FILES,sha,require_hash,check_identity,consume

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--artifact",type=pathlib.Path,required=True)
    p.add_argument("--export-name",required=True)
    p.add_argument("--igata-bin",type=pathlib.Path,required=True)
    p.add_argument("--verus",type=pathlib.Path,required=True)
    p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--min-free-bytes",type=int,default=0)
    p.add_argument("--pause-file",type=pathlib.Path)
    p.add_argument("--timeout",type=int,default=120)
    a=p.parse_args()
    for key in ("artifact","igata_bin","verus","output"):
        setattr(a,key,getattr(a,key).resolve())
    if a.pause_file is not None:a.pause_file=a.pause_file.resolve()
    origin=a.artifact;out=a.output;out.mkdir(parents=True,exist_ok=False)
    source_receipt=origin/"evidence.json";e=json.loads(source_receipt.read_text())
    if e["status"]!="verified_named_typed_scalar_artifact":
        raise RuntimeError("a fully verified artifact is required for sidecar export")
    guest=origin/"guest";wasm=origin/"input.wasm"
    require_hash(wasm,e["input_sha256"]);require_hash(a.igata_bin,e["compiler_sha256"])
    require_hash(origin/"decoded.json",e["decoded_sha256"])
    files=dict(zip(GUEST_FILES,("part_sha256","lib_sha256","runtime_sha256","manifest_sha256")))
    hashes={n:e[k] for n,k in files.items()}
    for n,h in hashes.items():require_hash(guest/n,h)
    model=origin/"source-model"
    require_hash(model/"wasm_semantics.rs",e["independent_semantics_sha256"])
    for n in ARTIFACTS[2:]:require_hash(model/n,e["source_semantics_artifacts"][n])
    r=e["source_semantics_export"]
    if r["exit"]!=0 or r["errors"]!=0 or not r["verified"]:raise RuntimeError("source semantics were not verified")
    functions=decode(wasm.read_bytes());f=next((f for f in functions if f.export==a.export_name),None)
    if f is None:raise RuntimeError("selected export outside admitted artifact")
    row=e["functions"][f.index]
    if any(row[k]!=v for k,v in f.record().items()):raise RuntimeError("decoded selected function differs")
    results=row["results"]
    if set(results)!={"positive","wrong_value","wrong_fuel"} or results["positive"]["exit"]!=0 or results["positive"]["errors"]!=0 or any(
        results[n]["exit"]!=1 or results[n]["errors"]!=1 or not results[n]["expected_diagnostic"] or
        results[n]["verified"]!=results["positive"]["verified"]-1 for n in ("wrong_value","wrong_fuel")):
        raise RuntimeError("selected producer proof/negative gate incomplete")
    for name,h in row["proof_candidates_sha256"].items():
        require_hash(origin/f"f{f.index}"/(name+".rs"),h)
    bindings=checked_bindings((guest/"src/lib.rs").read_text(),(guest/"src/part0.rs").read_text(),functions)
    disp,export,func,target=bindings[f.index]
    if (target!=row["dispatcher_index"] or export!=row["export_lookup"] or func!=row["func_entry"]
        or digest(disp[1].encode())!=row["actual_dispatch_sha256"]):
        raise RuntimeError("selected producer actual mapping changed")
    prefix,_,_=native_prefix((guest/"src/runtime.rs").read_text())
    candidate=make_overlay(f.canonical_op,target,prefix,disp,"pub const WIDE:bool=false;")
    original=origin/f"f{f.index}"/"positive.rs"
    if candidate.encode()!=original.read_bytes():raise RuntimeError("export source not exact verified overlay")
    producer=out/"producer";producer.mkdir()
    source=producer/"scalar_proof.rs";source.write_text(candidate)
    for n in ARTIFACTS[2:]: (producer/n).write_bytes((model/n).read_bytes())
    resource_gate(a,out,"export exact selected typed-scalar sidecar")
    exported=verify(a.verus,["--crate-type","lib","--crate-name","igata_scalar_proof","--num-threads","1",
        "--no-cheating","--import","wasm_semantics=wasm_semantics.vir","--extern","wasm_semantics=libwasm_semantics.rlib",
        "--export","igata_scalar_proof.vir","--compile","-o","libigata_scalar_proof.rlib",source.name],
        producer,producer/"export.log",None,a.timeout)
    if exported["verified"]!=results["positive"]["verified"]:raise RuntimeError("selected producer proof count changed")
    artifact_hashes={n:sha(producer/n) for n in ARTIFACTS}
    sidecar=out/"sidecar";sidecar.mkdir()
    for n in ARTIFACTS:(sidecar/n).write_bytes((producer/n).read_bytes())
    identity={"schema":"igata.typed_scalar.sidecar.v1","function":f.record(),
        "input_sha256":e["input_sha256"],"decoded_sha256":e["decoded_sha256"],
        "compiler_sha256":e["compiler_sha256"],"independent_semantics_sha256":e["independent_semantics_sha256"],
        "actual_dispatch_sha256":row["actual_dispatch_sha256"],"dispatcher_index":target,
        "export_lookup":export,"func_entry":func,"proof_overlay_sha256":sha(source),
        "ordinary_generated_hashes":hashes,"proof_artifacts":artifact_hashes,"original_verified_receipt_sha256":sha(source_receipt)}
    put(sidecar/"identity.json",identity);pin=sha(sidecar/"identity.json")
    check_identity(sidecar,pin,guest,wasm)
    controls={}
    # Controls use separate short-lived copies; never modify the good
    # sidecar, generated guest, or previously verified artifact.
    import tempfile
    with tempfile.TemporaryDirectory(dir=out,prefix="identity-controls-") as tmp:
        tmp=pathlib.Path(tmp)
        bad=tmp/"manifest";bad.mkdir()
        put(bad/"identity.json",{**identity,"dispatcher_index":target+1})
        try:check_identity(bad,pin,guest,wasm)
        except RuntimeError as exc:
            if str(exc)!="sidecar manifest is not the pinned identity":raise
            controls["changed_manifest"]="rejected_before_import"
        else:raise RuntimeError("altered manifest accepted")
        bad=tmp/"artifact";bad.mkdir()
        (bad/"identity.json").write_bytes((sidecar/"identity.json").read_bytes())
        # First known artifact is corrupted; consumer must stop at that
        # precise hash before examining any later artifact.
        (bad/ARTIFACTS[0]).write_bytes(b"altered proof metadata")
        try:check_identity(bad,pin,guest,wasm)
        except RuntimeError as exc:
            if str(exc)!="identity mismatch: "+ARTIFACTS[0]:raise
            controls["changed_proof_metadata"]="rejected_before_import"
        else:raise RuntimeError("altered proof metadata accepted")
        bad=tmp/"guest";(bad/"src").mkdir(parents=True)
        (bad/GUEST_FILES[0]).write_bytes((guest/GUEST_FILES[0]).read_bytes()+b" ")
        try:check_identity(sidecar,pin,bad,wasm)
        except RuntimeError as exc:
            if str(exc)!="identity mismatch: part0.rs":raise
            controls["changed_generated_body"]="rejected_before_import"
        else:raise RuntimeError("altered generated body accepted")
        bad=tmp/"input.wasm";bad.write_bytes(wasm.read_bytes()+b"\0")
        try:check_identity(sidecar,pin,guest,bad)
        except RuntimeError as exc:
            if str(exc)!="identity mismatch: input.wasm":raise
            controls["changed_input"]="rejected_before_import"
        else:raise RuntimeError("altered input accepted")
    resource_gate(a,out,"source-free downstream consumer")
    downstream=consume(types.SimpleNamespace(sidecar=sidecar,identity_sha256=pin,guest=guest,input_wasm=wasm,
        verus=a.verus,output=out/"consumer",timeout=a.timeout))
    check_identity(sidecar,pin,guest,wasm)
    evidence={"status":"verified_typed_scalar_sidecar_reuse","scope":"selected exact arbitrary admitted emitted dispatcher, no-interruption modeled runtime only",
        "native_Instance_invoke_refinement":"unproved","ordinary_generated_artifact_unchanged":True,
        "identity":identity,"pinned_identity_sha256":pin,"producer_export":exported,"identity_negative_controls":controls,
        "source_free_downstream":downstream}
    put(out/"evidence.json",evidence);print(json.dumps(evidence,indent=2))
if __name__=="__main__":main()
