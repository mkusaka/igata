#!/usr/bin/env python3
"""Real arbitrary-name, signed-constant branch + countdown proof demonstration."""
from __future__ import annotations
import argparse,json,pathlib,tempfile,types,sys
sys.dont_write_bytecode=True
from verify_chain import HERE
from verify_typed_control import run

def validate_controls(u,p,v):
    if u["status"]!="unsupported_input" or u["compiler_invoked"] or u["solver_invoked"]:
        raise RuntimeError("unsupported depth reached verification")
    if p["status"]!="prepared_not_verified" or v["status"]!="verified_named_typed_control_artifact":
        raise RuntimeError("control proof/prepare status differs")
    for n in ("input_sha256","decoded_sha256","compiler_sha256","ordinary_generated_hashes",
              "independent_semantics_sha256","branch_constants_semantics_sha256","native_tick_sha256",
              "native_tick_tail_sha256","binding_negative_controls"):
        if p[n]!=v[n]:raise RuntimeError("prepared and final identity differ: "+n)
    if len(v["binding_negative_controls"])!=3 or len(v["functions"])!=2:
        raise RuntimeError("control demonstration function or binding controls missing")
    for a,b in zip(p["functions"],v["functions"]):
        if any(a[n]!=b[n] for n in a):raise RuntimeError("prepared function/candidate digest changed")
    if [(f["export"],f["kind"],f["taken"],f["not_taken"]) for f in v["functions"]]!=[
            ("Pick","branch",4294967295,2147483648),("RepeatUntilZero","countdown",None,None)]:
        raise RuntimeError("mixed arbitrary-name control shape differs")

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--igata-bin",type=pathlib.Path,required=True)
    p.add_argument("--semantics",type=pathlib.Path,default=HERE/"wasm_semantics.rs")
    p.add_argument("--branch-semantics",type=pathlib.Path,default=HERE/"wasm_branch_constants.rs")
    p.add_argument("--verus",type=pathlib.Path,required=True);p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--timeout",type=int,default=120);p.add_argument("--min-free-bytes",type=int,default=0)
    p.add_argument("--pause-file",type=pathlib.Path);a=p.parse_args()
    for n in ("igata_bin","semantics","branch_semantics","verus","output"):
        setattr(a,n,getattr(a,n).resolve())
    if a.pause_file is not None:a.pause_file=a.pause_file.resolve()
    if a.output.exists():raise RuntimeError("output already exists")
    with tempfile.TemporaryDirectory(dir=a.output.parent,prefix="igata-control-demo-") as d:
        d=pathlib.Path(d)
        good=d/"good.wasm";good.write_bytes(bytes.fromhex((HERE/"typed_control_demo.wasm.hex").read_text()))
        bad=d/"bad.wasm";bad.write_bytes(bytes.fromhex((HERE/"typed_control_wrong_depth.wasm.hex").read_text()))
        def args(inp,out,prepare):
            return types.SimpleNamespace(**{**vars(a),"input_wasm":inp,"output":out,"prepare_only":prepare})
        unsupported=d/"unsupported"
        if run(args(bad,unsupported,True))!=2 or (unsupported/"guest").exists() or (unsupported/"source-model").exists():
            raise RuntimeError("wrong depth was not rejected before generation")
        prepared=d/"prepared"
        if run(args(good,prepared,True))!=0 or (prepared/"source-model").exists():
            raise RuntimeError("prepare-only control candidate generation failed")
        if run(args(good,a.output,False))!=0:raise RuntimeError("actual mixed control artifact verification failed")
        u=(unsupported/"unsupported.json").read_bytes();r=(prepared/"evidence.json").read_bytes()
        validate_controls(json.loads(u),json.loads(r),json.loads((a.output/"evidence.json").read_bytes()))
        (a.output/"unsupported-control.json").write_bytes(u)
        (a.output/"preparation-control.json").write_bytes(r)
        print("mixed control actual verified/prepare identity and unsupported depth controls pass")
if __name__=="__main__":main()
