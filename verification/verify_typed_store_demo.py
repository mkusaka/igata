#!/usr/bin/env python3
"""Demonstrate actual arbitrary-name memory/global attachments on two modules."""
from __future__ import annotations
import argparse,json,pathlib,tempfile,types,sys
sys.dont_write_bytecode=True
from verify_chain import HERE
from verify_typed_store import run

def validate_controls(u,p,v):
    if u["status"]!="unsupported_input" or u["compiler_invoked"] or u["solver_invoked"]:
        raise RuntimeError("unsupported state input reached compiler/solver")
    if p["status"]!="prepared_not_verified" or v["status"]!="verified_named_typed_store_artifact":
        raise RuntimeError("invalid stateful proof preparation or verification status")
    for n in ("input_sha256","decoded_sha256","module","compiler_sha256","source_crate","independent_semantics_sha256",
              "ordinary_generated_hashes","native_tick_sha256","native_tick_tail_sha256","binding_negative_controls","functions"):
        if p[n]!=v[n]:raise RuntimeError("prepared and verified stateful artifact differs: "+n)
    if (len(v["functions"])!=2 or set(v["dispatchers"])!={str(f["dispatcher_index"]) for f in v["functions"]}
        or len(v["binding_negative_controls"])!=4):
        raise RuntimeError("expected both named exports, all distinct actual dispatchers, four identity controls")
    for key,row in p["dispatchers"].items():
        if any(row[n]!=v["dispatchers"][key][n] for n in row):raise RuntimeError("prepared stateful proof candidate differs")
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--igata-bin",type=pathlib.Path,required=True)
    p.add_argument("--source-proof",type=pathlib.Path,required=True,help="exact verified independent typed-control source model receipt")
    p.add_argument("--semantics",type=pathlib.Path,default=HERE/"wasm_semantics.rs")
    p.add_argument("--verus",type=pathlib.Path,required=True);p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--timeout",type=int,default=120);p.add_argument("--min-free-bytes",type=int,default=0)
    p.add_argument("--pause-file",type=pathlib.Path);a=p.parse_args()
    for n in ("igata_bin","source_proof","semantics","verus","output","pause_file"):
        if getattr(a,n) is not None:setattr(a,n,getattr(a,n).resolve())
    a.output.mkdir(parents=True,exist_ok=False)
    for kind in ("memory","global"):
        with tempfile.TemporaryDirectory(dir=a.output,prefix="stateful-proof-demo-") as d:
            d=pathlib.Path(d)
            good=d/"good.wasm";good.write_bytes(bytes.fromhex((HERE/f"typed_store_{kind}_demo.wasm.hex").read_text()))
            bad=d/"bad.wasm";bad.write_bytes(bytes.fromhex((HERE/f"typed_store_{kind}_unsupported.wasm.hex").read_text()))
            def args(inp,out,prepare):
                return types.SimpleNamespace(**{**vars(a),"input_wasm":inp,"output":out,"prepare_only":prepare})
            unsupported=d/"unsupported"
            if run(args(bad,unsupported,True))!=2 or (unsupported/"guest").exists() or (unsupported/"source-model").exists():
                raise RuntimeError("unsupported state input reached generation")
            prepared=d/"prepared"
            if run(args(good,prepared,True))!=0 or (prepared/"source-model").exists():
                raise RuntimeError("stateful prepare-only failed")
            actual=a.output/kind
            if run(args(good,actual,False))!=0:raise RuntimeError("stateful proof failed")
            u=(unsupported/"unsupported.json").read_bytes();r=(prepared/"evidence.json").read_bytes()
            validate_controls(json.loads(u),json.loads(r),json.loads((actual/"evidence.json").read_bytes()))
            (actual/"unsupported-control.json").write_bytes(u);(actual/"preparation-control.json").write_bytes(r)
    print("memory and global arbitrary stateful attachments/identity/unsupported controls passed")
if __name__=="__main__":main()
