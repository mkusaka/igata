#!/usr/bin/env python3
"""Re-export the same verified named alias in each actual stateful demo."""
from __future__ import annotations
import argparse,json,pathlib,subprocess,sys
sys.dont_write_bytecode=True
from consume_typed_store_sidecar import ARTIFACTS,FILES,sha,check_identity
from verify_typed_scalar import put
HERE=pathlib.Path(__file__).resolve().parent
MUTANTS={"wrong_write","wrong_fuel","wrong_frame"}
CONTROLS={"manifest_pin","forged_dispatcher_identity_even_with_rehashed_manifest","input_bytes","ordinary_generated_bytes","proof_artifact_bytes"}

def validate(doc,parent,parent_sha):
    i=doc["identity"];c=doc["consumer"];r=c["results"];pos=r["positive"]
    f=next(f for f in parent["functions"] if f["export"]=="Second");d=parent["dispatchers"][str(f["dispatcher_index"])]
    return (doc["status"]=="verified_reusable_named_stateful_sidecar"
        and i["original_verified_receipt_sha256"]==parent_sha and i["ordinary_generated_hashes"]==parent["ordinary_generated_hashes"]
        and i["input_sha256"]==parent["input_sha256"] and i["decoded_sha256"]==parent["decoded_sha256"]
        and i["compiler_sha256"]==parent["compiler_sha256"] and i["independent_semantics_sha256"]==parent["independent_semantics_sha256"]
        and i["module"]==parent["module"] and all(i["function"][k]==f[k] for k in i["function"])
        and i["function"]["index"]==f["index"] and f["dispatcher_index"]==0
        and all(i[k]==f[k] for k in ("dispatcher_index","func_entry","actual_dispatch_sha256","typed_export_wrapper_sha256"))
        and i["proof_overlay_sha256"]==d["candidates"]["positive"] and set(i["proof_artifacts"])==set(ARTIFACTS)
        and all(i["proof_artifacts"][n]==parent["source_artifacts"][n] for n in ARTIFACTS[2:])
        and set(i["ordinary_generated_hashes"])==set(FILES) and doc["producer_reproof"]["exit"]==0
        and doc["producer_reproof"]["errors"]==0 and doc["producer_reproof"]["verified"]==d["results"]["positive"]["verified"]
        and doc["ordinary_guest_untouched"] is True and doc["consumer_producer_source_present"] is False
        and set(doc["identity_negative_controls"])==CONTROLS and len(doc["identity_negative_controls"])==len(CONTROLS)
        and c["status"]=="verified_source_free_typed_store_consumer" and c["identity_sha256"]==doc["identity_sha256"]
        and c["selected_function"]==i["function"] and c["dispatcher_index"]==f["dispatcher_index"]
        and set(c["imported_proof_artifacts"])==set(ARTIFACTS) and set(r)==MUTANTS|{"positive"}
        and pos["exit"]==0 and pos["errors"]==0 and pos["verified"]==(2 if parent["module"]["kind"]=="global_roundtrip" else 1)
        and not pos["diagnostics"] and all(r[n]["exit"]==1 and r[n]["errors"]==1 and r[n]["verified"]==pos["verified"]-1
            and r[n]["diagnostics"]==["postcondition not satisfied"] for n in MUTANTS)
        and doc["native_Instance_invoke_refinement"]=="unproved" and c["ordinary_native_Instance_invoke_refinement"]=="unproved")
def main():
    p=argparse.ArgumentParser(description=__doc__)
    for n in ("artifact","source-proof","igata-bin","verus","output"):p.add_argument("--"+n,type=pathlib.Path,required=True)
    p.add_argument("--timeout",type=int,default=120);a=p.parse_args()
    a.output=a.output.resolve();a.output.mkdir(parents=True,exist_ok=False);rs={}
    for kind in ("global","memory"):
        origin=a.artifact.resolve()/kind;out=a.output/kind
        cmd=[sys.executable,str(HERE/"export_typed_store_sidecar.py"),"--artifact",str(origin),"--source-proof",str(a.source_proof.resolve()),"--igata-bin",str(a.igata_bin.resolve()),"--verus",str(a.verus.resolve()),"--output",str(out),"--export-name","Second","--timeout",str(a.timeout)]
        subprocess.run(cmd,check=True,timeout=a.timeout*6)
        doc=json.loads((out/"evidence.json").read_text());parent_path=origin/"evidence.json";parent=json.loads(parent_path.read_text())
        if not validate(doc,parent,sha(parent_path)):raise RuntimeError("actual stateful sidecar receipt mismatch: "+kind)
        check_identity(out/"sidecar",doc["identity_sha256"],origin/"guest",origin/"input.wasm")
        rs[kind]={"status":"pass","evidence_sha256":sha(out/"evidence.json"),"identity_sha256":doc["identity_sha256"]}
    put(a.output/"evidence.json",{"status":"verified_named_stateful_sidecar_demo","modules":rs});print("VERIFIED both source-free stateful demos")
if __name__=="__main__":main()
