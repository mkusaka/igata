#!/usr/bin/env python3
"""Actual CI demonstration of arbitrary-input typed scalar proof attachment."""
from __future__ import annotations
import argparse,json,pathlib,tempfile,types
from verify_chain import HERE
from verify_typed_scalar import run

def validate_controls(unsupported,prepared,verified):
    if (unsupported["status"]!="unsupported_input" or unsupported["compiler_invoked"] or unsupported["solver_invoked"]
        or unsupported["reason"]!="extra instruction or missing End"):
        raise RuntimeError("extra instruction was not rejected before compiler/solver")
    if prepared["status"]!="prepared_not_verified" or verified["status"]!="verified_named_typed_scalar_artifact":
        raise RuntimeError("invalid proof attachment/verification statuses")
    for key in ("input_sha256","decoded_sha256","compiler_sha256","independent_semantics_sha256","part_sha256",
                "runtime_sha256","lib_sha256","manifest_sha256","distinct_dispatchers","binding_negative_controls"):
        if prepared[key]!=verified[key]:raise RuntimeError("prepare and verified artifacts differ: "+key)
    if verified["distinct_dispatchers"]!=3 or len(verified["functions"])!=4 or len(verified["binding_negative_controls"])!=4:
        raise RuntimeError("arbitrary-name demo coverage or dedup controls absent")
    actual=[(r["export"],r["index"],r["dispatcher_index"]) for r in verified["functions"]]
    if actual!=[("CmpAlpha",0,0),("WideLow",1,1),("CmpBeta",2,0),("SignedNarrow",3,3)]:
        raise RuntimeError("arbitrary-named dedup mapping changed")
    for p,v in zip(prepared["functions"],verified["functions"]):
        if any(p[k]!=v[k] for k in p):
            raise RuntimeError("prepared proof candidate or source mapping changed")
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--igata-bin",type=pathlib.Path,required=True)
    p.add_argument("--verus",type=pathlib.Path,required=True)
    p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--semantics",type=pathlib.Path,default=HERE/"wasm_semantics.rs")
    p.add_argument("--timeout",type=int,default=120)
    p.add_argument("--min-free-bytes",type=int,default=0)
    p.add_argument("--pause-file",type=pathlib.Path)
    a=p.parse_args()
    a.igata_bin=a.igata_bin.resolve(strict=True);a.verus=a.verus.resolve(strict=True)
    a.semantics=a.semantics.resolve(strict=True);a.output=a.output.resolve()
    if a.pause_file is not None:a.pause_file=a.pause_file.resolve()
    if a.output.exists():raise ValueError("output already exists")
    with tempfile.TemporaryDirectory(prefix="igata-typed-scalar-demo-",dir=a.output.parent) as tmp:
        tmp=pathlib.Path(tmp)
        good=tmp/"demo.wasm";good.write_bytes(bytes.fromhex((HERE/"typed_scalar_demo.wasm.hex").read_text()))
        bad=tmp/"extra.wasm";bad.write_bytes(bytes.fromhex((HERE/"typed_scalar_extra_instruction.wasm.hex").read_text()))
        def args(source,output,prepare):
            return types.SimpleNamespace(**{**vars(a),"input_wasm":source,"output":output,"prepare_only":prepare})
        unsupported=tmp/"unsupported"
        if run(args(bad,unsupported,True))!=2 or (unsupported/"guest").exists() or (unsupported/"source-model").exists():
            raise RuntimeError("extra instruction reached compiler or solver")
        prepared=tmp/"prepared"
        if run(args(good,prepared,True))!=0 or (prepared/"source-model").exists():
            raise RuntimeError("prepare-only proof attachment executed solver")
        if run(args(good,a.output,False))!=0:raise RuntimeError("actual typed scalar demo failed")
        u=(unsupported/"unsupported.json").read_bytes();r=(prepared/"evidence.json").read_bytes()
        validate_controls(json.loads(u),json.loads(r),json.loads((a.output/"evidence.json").read_bytes()))
        (a.output/"unsupported-control.json").write_bytes(u)
        (a.output/"preparation-control.json").write_bytes(r)
        print("decoded arbitrary input/dedup/unsupported/prepare-only controls all pass")
if __name__=="__main__":main()
